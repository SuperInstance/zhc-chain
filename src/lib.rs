//! Zero Holonomy Consensus (ZHC) — blockchain without voting.
//!
//! This library implements a proof-of-concept blockchain consensus mechanism
//! based on holonomy measurement over constraint graphs. Instead of requiring
//! a 2/3 honest supermajority (PBFT) or proof of work (PoW), ZHC detects
//! Byzantine behavior by measuring holonomy around fundamental cycles in a
//! constraint graph formed by connected nodes.
//!
//! ## Key insight
//! ZHC does not vote. It measures. Any node in any cycle that deviates from
//! the identity transformation produces non-zero holonomy, allowing exact
//! identification of the violator.

use std::collections::{HashMap, HashSet, VecDeque};

// ---------------------------------------------------------------------------
// Core types
// ---------------------------------------------------------------------------

/// A ZHC-Blockchain node.
#[derive(Clone, Debug)]
pub struct ZHCNode {
    pub id: u64,
    pub state: ChainState,
    pub neighbors: Vec<u64>,
    pub transactions: Vec<Transaction>,
    pub known_peers: HashMap<u64, PeerInfo>,
    pub byzantine: bool,
    pub next_tx_id: u64,
    pub next_nonce: u64,
}

/// The chain state tracked by a node.
#[derive(Clone, Debug, PartialEq)]
pub struct ChainState {
    pub block_height: u64,
    pub state_hash: [u8; 32],
    /// Current holonomy measurement (0.0 = consensus).
    pub holonomy: f64,
    pub last_check: u64,
}

impl Default for ChainState {
    fn default() -> Self {
        Self {
            block_height: 0,
            state_hash: [0u8; 32],
            holonomy: 0.0,
            last_check: 0,
        }
    }
}

/// A simulated transaction between two nodes.
#[derive(Clone, Debug, PartialEq)]
pub struct Transaction {
    pub id: u64,
    pub from: u64,
    pub to: u64,
    pub amount: f64,
    pub nonce: u64,
    /// Simulated transaction hash.
    pub hash: [u8; 32],
}

impl Transaction {
    pub fn new(id: u64, from: u64, to: u64, amount: f64, nonce: u64) -> Self {
        let mut hasher = blake3::Hasher::new();
        hasher.update(&id.to_le_bytes());
        hasher.update(&from.to_le_bytes());
        hasher.update(&to.to_le_bytes());
        hasher.update(&amount.to_le_bytes());
        hasher.update(&nonce.to_le_bytes());
        let hash = hasher.finalize();
        Self {
            id,
            from,
            to,
            amount,
            nonce,
            hash: *hash.as_bytes(),
        }
    }
}

/// A block in the chain.
#[derive(Clone, Debug, PartialEq)]
pub struct Block {
    pub height: u64,
    pub transactions: Vec<Transaction>,
    pub state_hash: [u8; 32],
    pub proposer: u64,
    pub holonomy_check: HolonomyCheck,
}

/// Result of a holonomy measurement for a proposed block.
#[derive(Clone, Debug, PartialEq)]
pub struct HolonomyCheck {
    /// The fundamental cycles that were measured.
    pub cycles: Vec<Vec<u64>>,
    /// Computed holonomy for each cycle.
    pub cycle_holonomies: Vec<f64>,
    /// Whether consensus was reached (all cycles near zero).
    pub consensus_reached: bool,
    /// Nodes with non-zero holonomy contribution.
    pub violators: Vec<u64>,
    /// Per-node holonomy contribution.
    pub node_holonomies: HashMap<u64, f64>,
}

/// Information about a known peer.
#[derive(Clone, Debug, PartialEq)]
pub struct PeerInfo {
    pub node_id: u64,
    pub state_hash: [u8; 32],
    pub last_seen: u64,
}

// ---------------------------------------------------------------------------
// ConstraintGraph — the topological foundation of ZHC
// ---------------------------------------------------------------------------

/// A constraint graph representing the connectivity and trust topology of nodes.
#[derive(Clone, Debug)]
pub struct ConstraintGraph {
    pub nodes: Vec<u64>,
    pub edges: Vec<(u64, u64)>,
}

impl ConstraintGraph {
    pub fn new() -> Self {
        Self {
            nodes: Vec::new(),
            edges: Vec::new(),
        }
    }

    /// Create a graph from a list of node IDs, forming a cycle-connected topology.
    /// Each node connects to at least 2 others to satisfy Laman rigidity.
    pub fn from_nodes(node_ids: &[u64]) -> Self {
        let nodes = node_ids.to_vec();
        let n = nodes.len();
        let mut edges = Vec::new();

        if n == 0 {
            return Self { nodes, edges };
        }

        if n == 1 {
            // Single node — no edges needed
            return Self { nodes, edges };
        }

        // Create a cycle topology: each node connected to next, and last to first
        // This gives E = V for V >= 3, which satisfies E >= 2V-3 for small graphs
        // Actually for V=3, 2V-3 = 3, so E = V = 3 is exactly the minimum for rigid
        for i in 0..n {
            edges.push((nodes[i], nodes[(i + 1) % n]));
        }

        // For Laman rigidity, E >= 2V-3 is needed.
        // With just V edges, for V > 3, E = V < 2V-3, so add extra edges.
        if n > 3 {
            // Add bracing edges: connect every node to node at distance ~n/2
            let offset = n / 2;
            for i in 0..n {
                let j = (i + offset) % n;
                if j != (i + 1) % n && j != i {
                    let edge = if nodes[i] < nodes[j] {
                        (nodes[i], nodes[j])
                    } else {
                        (nodes[j], nodes[i])
                    };
                    if !edges.contains(&edge) {
                        edges.push(edge);
                    }
                }
            }
        }

        // Deduplicate
        edges.sort();
        edges.dedup();

        Self { nodes, edges }
    }

    /// Number of vertices.
    pub fn v(&self) -> usize {
        self.nodes.len()
    }

    /// Number of edges.
    pub fn e(&self) -> usize {
        self.edges.len()
    }

    /// Check Laman rigidity condition: E >= 2V - 3
    pub fn is_laman_rigid(&self) -> bool {
        let v = self.v();
        let e = self.e();
        if v <= 1 {
            return true;
        }
        e >= 2 * v - 3
    }

    /// Compute the deficiency relative to Laman rigidity.
    pub fn laman_deficiency(&self) -> i64 {
        let v = self.v() as i64;
        let e = self.e() as i64;
        (2 * v - 3) - e
    }

    /// Get adjacency list for a node.
    pub fn neighbors(&self, node_id: u64) -> Vec<u64> {
        let mut result = Vec::new();
        for &(a, b) in &self.edges {
            if a == node_id {
                result.push(b);
            } else if b == node_id {
                result.push(a);
            }
        }
        result
    }

    /// Return neighbor pairs for adjacency.
    pub fn adjacency_pairs(&self) -> Vec<(u64, u64)> {
        self.edges.clone()
    }

    /// Compute fundamental cycles using spanning tree + chord enumeration.
    /// Returns list of cycles, each as a list of node IDs in order.
    pub fn fundamental_cycles(&self) -> Vec<Vec<u64>> {
        if self.v() == 0 {
            return Vec::new();
        }

        // Build adjacency map
        let mut adj: HashMap<u64, Vec<u64>> = HashMap::new();
        for &node in &self.nodes {
            adj.entry(node).or_default();
        }
        for &(a, b) in &self.edges {
            adj.entry(a).or_default().push(b);
            adj.entry(b).or_default().push(a);
        }

        // BFS to find spanning tree
        let start = self.nodes[0];
        let mut visited = HashSet::new();
        let mut parent: HashMap<u64, u64> = HashMap::new();
        let mut queue = VecDeque::new();
        visited.insert(start);
        queue.push_back(start);

        while let Some(node) = queue.pop_front() {
            for &nb in adj.get(&node).unwrap_or(&vec![]) {
                if !visited.contains(&nb) {
                    visited.insert(nb);
                    parent.insert(nb, node);
                    queue.push_back(nb);
                }
            }
        }

        // Tree edges and chord edges
        let tree_edges: HashSet<(u64, u64)> = parent
            .iter()
            .map(|(&child, &p)| {
                if child < p {
                    (child, p)
                } else {
                    (p, child)
                }
            })
            .collect();

        let mut chord_edges = Vec::new();
        for &(a, b) in &self.edges {
            let edge = if a < b { (a, b) } else { (b, a) };
            if !tree_edges.contains(&edge) {
                chord_edges.push((a, b));
            }
        }

        // Each chord edge creates a fundamental cycle
        let mut cycles = Vec::new();
        for &(a, b) in &chord_edges {
            let cycle = self.path_between(&parent, a, b);
            if !cycle.is_empty() {
                cycles.push(cycle);
            }
        }

        cycles
    }

    /// Find the path between two nodes through the spanning tree (returns the cycle).
    fn path_between(&self, parent: &HashMap<u64, u64>, a: u64, b: u64) -> Vec<u64> {
        // Find ancestors of a
        let mut ancestors_a = HashMap::new();
        let mut cur = a;
        let mut dist = 0u64;
        ancestors_a.insert(cur, dist);
        while let Some(&p) = parent.get(&cur) {
            dist += 1;
            ancestors_a.insert(p, dist);
            cur = p;
        }

        // Walk up from b until we hit an ancestor of a
        cur = b;
        let mut path_b = Vec::new();
        let mut meeting = None;
        loop {
            if let Some(&da) = ancestors_a.get(&cur) {
                meeting = Some((cur, da));
                break;
            }
            path_b.push(cur);
            if let Some(&p) = parent.get(&cur) {
                cur = p;
            } else {
                break; // no meeting — shouldn't happen in a connected graph
            }
        }

        if meeting.is_none() {
            return Vec::new();
        }
        let (meet_node, _) = meeting.unwrap();

        // Build path from a to meet_node
        let mut path_a = Vec::new();
        cur = a;
        while cur != meet_node {
            path_a.push(cur);
            cur = parent[&cur];
        }
        path_a.push(meet_node);

        // Combine: path_a (a → meet) + path_b reversed (meet → b) + chord (b → a)
        // Actually the full cycle is: a → ... → meet ← ... ← b → a
        // Let's build: a → ... → meet → ... (down from meet to b) → a
        // path_b contains nodes from b up to (but not including) meet_node
        // we need them in reverse

        let mut cycle = Vec::new();
        // From a to meet (inclusive)
        cycle.extend_from_slice(&path_a);
        // From path_b reversed (meet's child → b)
        for &node in path_b.iter().rev() {
            cycle.push(node);
        }
        // Close: back to a

        cycle
    }

    /// Compute β1 = E - V + C (C = connected components).
    /// β1 > V - 2 indicates coordination anomalies.
    pub fn emergence(&self) -> i64 {
        let v = self.v() as i64;
        let e = self.e() as i64;
        let c = self.connected_components() as i64;
        e - v + c
    }

    /// Emergence flag — β1 > V - 2
    pub fn emergence_anomaly(&self) -> bool {
        let v = self.v() as i64;
        self.emergence() > v - 2
    }

    /// Count connected components.
    pub fn connected_components(&self) -> usize {
        let mut visited = HashSet::new();
        let mut components = 0;

        let adj = self.build_adjacency();

        for &node in &self.nodes {
            if !visited.contains(&node) {
                components += 1;
                let mut stack = vec![node];
                while let Some(cur) = stack.pop() {
                    if visited.contains(&cur) {
                        continue;
                    }
                    visited.insert(cur);
                    for &nb in adj.get(&cur).unwrap_or(&vec![]) {
                        if !visited.contains(&nb) {
                            stack.push(nb);
                        }
                    }
                }
            }
        }
        components
    }

    fn build_adjacency(&self) -> HashMap<u64, Vec<u64>> {
        let mut adj: HashMap<u64, Vec<u64>> = HashMap::new();
        for &node in &self.nodes {
            adj.entry(node).or_default();
        }
        for &(a, b) in &self.edges {
            adj.entry(a).or_default().push(b);
            adj.entry(b).or_default().push(a);
        }
        adj
    }

    /// Ensure Laman rigidity by adding edges if needed.
    pub fn ensure_rigid(&mut self) -> Vec<(u64, u64)> {
        let mut added = Vec::new();
        while !self.is_laman_rigid() {
            // Find two unconnected nodes and connect them
            let mut best: Option<(u64, u64)> = None;
            for &a in &self.nodes {
                for &b in &self.nodes {
                    if a >= b {
                        continue;
                    }
                    let edge = (a, b);
                    if !self.edges.contains(&edge) {
                        // Prefer connecting nodes that are far apart in the current topology
                        let dist = self.distance(a, b);
                        if best.is_none() || dist > self.distance(best.unwrap().0, best.unwrap().1) {
                            best = Some((a, b));
                        }
                    }
                }
            }
            if let Some((a, b)) = best {
                let edge = if a < b { (a, b) } else { (b, a) };
                self.edges.push(edge);
                added.push(edge);
            } else {
                break;
            }
        }
        self.edges.sort();
        self.edges.dedup();
        added
    }

    /// Approximate distance (BFS) between two nodes.
    fn distance(&self, a: u64, b: u64) -> usize {
        if a == b {
            return 0;
        }
        let adj = self.build_adjacency();
        let mut visited = HashSet::new();
        let mut queue = VecDeque::new();
        visited.insert(a);
        queue.push_back((a, 0));

        while let Some((cur, d)) = queue.pop_front() {
            for &nb in adj.get(&cur).unwrap_or(&vec![]) {
                if nb == b {
                    return d + 1;
                }
                if !visited.contains(&nb) {
                    visited.insert(nb);
                    queue.push_back((nb, d + 1));
                }
            }
        }
        usize::MAX
    }
}

// ---------------------------------------------------------------------------
// ZHC Consensus
// ---------------------------------------------------------------------------

/// Zero Holonomy Consensus engine.
#[derive(Clone, Debug)]
pub struct ZHCConsensus {
    pub nodes: Vec<ZHCNode>,
    pub committed_blocks: Vec<Block>,
    pub constraint_graph: ConstraintGraph,
    pub round: u64,
}

impl ZHCConsensus {
    /// Create a new consensus network with the given node IDs.
    pub fn new(node_ids: &[u64]) -> Self {
        let constraint_graph = ConstraintGraph::from_nodes(node_ids);
        let mut nodes = Vec::new();

        for &id in node_ids {
            let neighbors = constraint_graph.neighbors(id);
            let mut known_peers = HashMap::new();
            for &nb_id in node_ids {
                if nb_id != id {
                    known_peers.insert(
                        nb_id,
                        PeerInfo {
                            node_id: nb_id,
                            state_hash: [0u8; 32],
                            last_seen: 0,
                        },
                    );
                }
            }

            nodes.push(ZHCNode {
                id,
                state: ChainState::default(),
                neighbors,
                transactions: Vec::new(),
                known_peers,
                byzantine: false,
                next_tx_id: 1,
                next_nonce: 1,
            });
        }

        Self {
            nodes,
            committed_blocks: Vec::new(),
            constraint_graph,
            round: 0,
        }
    }

    /// Create a default 5-node network.
    pub fn default_network() -> Self {
        Self::new(&[1, 2, 3, 4, 5])
    }

    /// Enable or disable Byzantine behavior on a node.
    pub fn set_byzantine(&mut self, node_id: u64, enabled: bool) {
        if let Some(node) = self.nodes.iter_mut().find(|n| n.id == node_id) {
            node.byzantine = enabled;
        }
    }

    /// Create a new transaction.
    pub fn create_transaction(
        &mut self,
        from: u64,
        to: u64,
        amount: f64,
    ) -> Option<Transaction> {
        let from_node = self.nodes.iter_mut().find(|n| n.id == from)?;
        let tx_id = from_node.next_tx_id;
        let nonce = from_node.next_nonce;
        from_node.next_tx_id += 1;
        from_node.next_nonce += 1;
        let tx = Transaction::new(tx_id, from, to, amount, nonce);
        Some(tx)
    }

    /// Propose a block with the given transaction. Returns the proposed block.
    pub fn propose_block(&mut self, tx: Transaction) -> Option<Block> {
        let proposer_id = tx.from;
        let proposer_idx = self.nodes.iter().position(|n| n.id == proposer_id)?;

        self.round += 1;

        // Build the block
        let mut block_hash_hasher = blake3::Hasher::new();
        block_hash_hasher.update(&tx.hash);
        block_hash_hasher.update(&self.round.to_le_bytes());
        let state_hash = *block_hash_hasher.finalize().as_bytes();

        // Measure holonomy across the constraint graph
        let holonomy_check = if self.nodes[proposer_idx].byzantine {
            // Byzantine node applies a non-identity transformation
            self.measure_holonomy(&tx, state_hash, proposer_id, true)
        } else {
            self.measure_holonomy(&tx, state_hash, proposer_id, false)
        };

        let block = Block {
            height: self.committed_blocks.len() as u64 + 1,
            transactions: vec![tx],
            state_hash,
            proposer: proposer_id,
            holonomy_check: holonomy_check.clone(),
        };

        // Commit if consensus reached
        if holonomy_check.consensus_reached {
            self.committed_blocks.push(block.clone());

            // Update node states
            for node in &mut self.nodes {
                node.state.block_height = self.committed_blocks.len() as u64;
                node.state.state_hash = state_hash;
                node.state.holonomy = holonomy_check.cycle_holonomies.iter().sum();
                node.state.last_check = self.round;
            }
        }

        Some(block)
    }

    /// Measure holonomy across the constraint graph for a proposed block.
    /// Returns a HolonomyCheck showing which cycles detected violations.
    fn measure_holonomy(
        &self,
        tx: &Transaction,
        block_hash: [u8; 32],
        _proposer: u64,
        proposer_byzantine: bool,
    ) -> HolonomyCheck {
        let cycles = self.constraint_graph.fundamental_cycles();
        let mut cycle_holonomies = Vec::new();
        let mut node_holonomies: HashMap<u64, f64> = HashMap::new();
        let mut violators = Vec::new();
        for cycle in &cycles {
            let holonomy = self.compute_cycle_holonomy(
                cycle,
                tx,
                block_hash,
                proposer_byzantine,
                &mut node_holonomies,
            );
            cycle_holonomies.push(holonomy);
        }

        // Collect violators
        for (&node_id, &h) in &node_holonomies {
            if h > 0.01 {
                violators.push(node_id);
            }
        }
        violators.sort();
        violators.dedup();

        // Consensus reached if all cycle holonomies are near zero
        let consensus_reached = cycle_holonomies
            .iter()
            .all(|h| *h < 0.01);

        HolonomyCheck {
            cycles,
            cycle_holonomies,
            consensus_reached,
            violators,
            node_holonomies,
        }
    }

    /// Compute holonomy for a single fundamental cycle.
    ///
    /// Each node in the cycle applies a transformation to the block hash.
    /// Honest nodes: identity (holonomy = 0)
    /// Byzantine nodes: non-identity (produce non-zero holonomy)
    ///
    /// Holonomy = sum over edges of |T_i(hash) - hash| normalized
    fn compute_cycle_holonomy(
        &self,
        cycle: &[u64],
        tx: &Transaction,
        block_hash: [u8; 32],
        proposer_byzantine: bool,
        node_holonomies: &mut HashMap<u64, f64>,
    ) -> f64 {
        let mut total = 0.0;

        for &node_id in cycle {
            // Find the node
            let node = match self.nodes.iter().find(|n| n.id == node_id) {
                Some(n) => n,
                None => continue,
            };

            // Determine if this node applies a non-identity transformation
            let is_byzantine = node.byzantine || (node_id == tx.from && proposer_byzantine);

            // Compute transformation
            // Honest: T(hash) = hash → holonomy contribution = 0
            // Byzantine: T(hash) = modified → holonomy contribution > 0
            let contribution = if is_byzantine {
                // Byzantine: modify hash by XORing with tx hash
                // The magnitude depends on how different the result is
                let modified = self.byzantine_transform(&block_hash, tx);
                self.hash_distance(&block_hash, &modified)
            } else {
                // Honest: identity transformation
                0.0
            };

            total += contribution;
            *node_holonomies.entry(node_id).or_insert(0.0) += contribution;
        }

        total
    }

    /// Byzantine transformation: modifies the block hash.
    fn byzantine_transform(&self, hash: &[u8; 32], tx: &Transaction) -> [u8; 32] {
        let mut result = [0u8; 32];
        for i in 0..32 {
            result[i] = hash[i] ^ tx.hash[i];
        }
        result
    }

    /// Compute normalized Hamming-like distance between two hashes.
    /// Returns 0.0 if identical, > 0.0 otherwise.
    /// Normalized to [0, 1] range.
    fn hash_distance(&self, a: &[u8; 32], b: &[u8; 32]) -> f64 {
        let mut diff = 0u64;
        for i in 0..32 {
            let xor = a[i] ^ b[i];
            diff += xor.count_ones() as u64;
        }
        // Max possible: 32 bytes × 8 bits = 256, so normalize
        diff as f64 / 256.0
    }

    /// Check if the constraint graph is Laman rigid.
    pub fn check_laman_rigidity(&self) -> bool {
        self.constraint_graph.is_laman_rigid()
    }

    /// Auto-extend graph to satisfy Laman rigidity.
    pub fn ensure_laman_rigid(&mut self) -> Vec<(u64, u64)> {
        self.constraint_graph.ensure_rigid()
    }

    /// Check for emergence anomalies.
    pub fn check_emergence(&self) -> bool {
        self.constraint_graph.emergence_anomaly()
    }

    /// Get emergence value β1.
    pub fn emergence_value(&self) -> i64 {
        self.constraint_graph.emergence()
    }

    /// Run the full consensus check, returning a summary.
    pub fn run_consensus_check(&self) -> ConsensusCheckResult {
        let cycles = self.constraint_graph.fundamental_cycles();
        let laman_ok = self.constraint_graph.is_laman_rigid();
        let emergence_val = self.constraint_graph.emergence();
        let emergence_anomaly = self.constraint_graph.emergence_anomaly();

        // Create a dummy check for status display
        let mut node_holonomies: HashMap<u64, f64> = HashMap::new();
        for node in &self.nodes {
            node_holonomies.insert(node.id, 0.0);
        }

        let committed_txs: Vec<&Transaction> = self
            .committed_blocks
            .iter()
            .flat_map(|b| b.transactions.iter())
            .collect();

        // Use max node block height as committed count
        let block_count = self.nodes.iter().map(|n| n.state.block_height).max().unwrap_or(0) as usize;

        ConsensusCheckResult {
            node_count: self.nodes.len(),
            committed_blocks: block_count,
            committed_transactions: committed_txs.len(),
            cycle_count: cycles.len(),
            cycles,
            laman_rigid: laman_ok,
            laman_deficiency: self.constraint_graph.laman_deficiency(),
            emergence: emergence_val,
            emergence_anomaly,
            node_holonomies,
            violators: Vec::new(),
            byzantine_nodes: self
                .nodes
                .iter()
                .filter(|n| n.byzantine)
                .map(|n| n.id)
                .collect(),
        }
    }

    /// Get node by ID.
    pub fn get_node(&self, id: u64) -> Option<&ZHCNode> {
        self.nodes.iter().find(|n| n.id == id)
    }
}

/// Result of a consensus check.
#[derive(Clone, Debug)]
pub struct ConsensusCheckResult {
    pub node_count: usize,
    pub committed_blocks: usize,
    pub committed_transactions: usize,
    pub cycle_count: usize,
    pub cycles: Vec<Vec<u64>>,
    pub laman_rigid: bool,
    pub laman_deficiency: i64,
    pub emergence: i64,
    pub emergence_anomaly: bool,
    pub node_holonomies: HashMap<u64, f64>,
    pub violators: Vec<u64>,
    pub byzantine_nodes: Vec<u64>,
}

// ---------------------------------------------------------------------------
// PBFT comparison data — for the `compare` command
// ---------------------------------------------------------------------------

/// Comparison metrics between ZHC and PBFT.
pub struct ComparisonMetrics {
    pub metric: &'static str,
    pub zhc: &'static str,
    pub pbft: &'static str,
}

pub fn zhc_vs_pbft_comparison() -> Vec<ComparisonMetrics> {
    vec![
        ComparisonMetrics {
            metric: "Honest majority required",
            zhc: "None (detects any violator in any cycle)",
            pbft: "2/3 supermajority (f+1 of 3f+1)",
        },
        ComparisonMetrics {
            metric: "Fault detection",
            zhc: "Exact (identifies violator per-node)",
            pbft: "Statistical (voting-based)",
        },
        ComparisonMetrics {
            metric: "Message complexity",
            zhc: "O(E) ≈ O(V) (neighbor broadcasts)",
            pbft: "O(V²) (all-to-all voting)",
        },
        ComparisonMetrics {
            metric: "Finality",
            zhc: "Immediate (holonomy = 0)",
            pbft: "After 2-phase commit",
        },
        ComparisonMetrics {
            metric: "Scalability",
            zhc: "O(V) (graph topology)",
            pbft: "O(V²) (all-to-all)",
        },
        ComparisonMetrics {
            metric: "Mathematical foundation",
            zhc: "Discrete holonomy + Laman rigidity",
            pbft: "Byzantine fault tolerance theory",
        },
        ComparisonMetrics {
            metric: "Byzantine tolerance",
            zhc: "f < V (any number, as long as clean path exists)",
            pbft: "f < V/3 (< 33%)",
        },
        ComparisonMetrics {
            metric: "Theoretical bound",
            zhc: "Any number of Byzantine nodes detectable if a clean cycle exists through honest nodes",
            pbft: "Cannot tolerate more than 33% Byzantine",
        },
    ]
}

#[cfg(test)]
mod tests;
