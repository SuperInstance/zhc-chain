//! zhc-chain — Zero Holonomy Consensus blockchain demo.
//!
//! CLI demo showing ZHC replacing PBFT/voting in a blockchain context.
//! Run `zhc-chain --help` for usage.
//!
//! State is persisted to ~/.zhc-chain/state.json between commands.

use clap::{Parser, Subcommand};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use zhc_chain::*;

#[derive(Parser)]
#[command(name = "zhc-chain", version, about = "Zero Holonomy Consensus — blockchain without voting")]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Initialize a new chain with N nodes
    Init {
        /// Number of nodes in the chain
        #[arg(long, default_value_t = 5)]
        nodes: usize,
    },
    /// Show chain state, consensus status, topology
    Status,
    /// Propose a transaction
    Propose {
        /// Sender node ID
        #[arg(long)]
        from: u64,
        /// Recipient node ID
        #[arg(long)]
        to: u64,
        /// Amount to transfer
        #[arg(long)]
        amount: f64,
    },
    /// Run consensus check, show measurements
    Check,
    /// Enable/disable Byzantine behavior on a node
    Byzantine {
        /// Node ID
        #[arg(long)]
        node: u64,
        /// Enable (or disable with --no)
        #[arg(long)]
        enable: bool,
    },
    /// Show constraint graph topology
    Graph,
    /// Show ZHC vs PBFT comparison metrics
    Compare,
}

fn state_path() -> PathBuf {
    let mut path = dirs_next().unwrap_or_else(|| PathBuf::from("."));
    path.push(".zhc-chain");
    std::fs::create_dir_all(&path).ok();
    path.push("state.json");
    path
}

fn dirs_next() -> Option<PathBuf> {
    // Try home dir
    if let Ok(home) = std::env::var("HOME") {
        Some(PathBuf::from(home))
    } else {
        None
    }
}

/// Create a basic serializable representation of consensus state.
/// We use a simplified JSON approach since ZHCConsensus has complex types.
fn serialize_state(consensus: &ZHCConsensus) -> String {
    #[derive(Serialize)]
    struct SerializableState {
        node_count: usize,
        committed_block_count: usize,
        constraint_graph_nodes: Vec<u64>,
        constraint_graph_edges: Vec<(u64, u64)>,
        node_states: Vec<SerializableNode>,
        round: u64,
    }
    #[derive(Serialize)]
    struct SerializableNode {
        id: u64,
        block_height: u64,
        holonomy: f64,
        byzantine: bool,
        next_tx_id: u64,
        next_nonce: u64,
    }

    let state = SerializableState {
        node_count: consensus.nodes.len(),
        committed_block_count: consensus.committed_blocks.len(),
        constraint_graph_nodes: consensus.constraint_graph.nodes.clone(),
        constraint_graph_edges: consensus.constraint_graph.edges.clone(),
        node_states: consensus
            .nodes
            .iter()
            .map(|n| SerializableNode {
                id: n.id,
                block_height: n.state.block_height,
                holonomy: n.state.holonomy,
                byzantine: n.byzantine,
                next_tx_id: n.next_tx_id,
                next_nonce: n.next_nonce,
            })
            .collect(),
        round: consensus.round,
    };

    serde_json::to_string_pretty(&state).unwrap_or_else(|_| "{}".to_string())
}

/// Reconstruct a ZHCConsensus from serialized state.
fn deserialize_state(json: &str) -> Option<ZHCConsensus> {
    #[derive(Deserialize)]
    struct SerializableState {
        node_count: usize,
        committed_block_count: usize,
        constraint_graph_nodes: Vec<u64>,
        constraint_graph_edges: Vec<(u64, u64)>,
        node_states: Vec<SerializableNode>,
        round: u64,
    }
    #[derive(Deserialize)]
    struct SerializableNode {
        id: u64,
        block_height: u64,
        holonomy: f64,
        byzantine: bool,
        next_tx_id: u64,
        next_nonce: u64,
    }

    let s: SerializableState = serde_json::from_str(json).ok()?;

    if s.node_count == 0 {
        return None;
    }

    let _committed_count = s.committed_block_count;

    let mut graph = ConstraintGraph::new();
    graph.nodes = s.constraint_graph_nodes.clone();
    graph.edges = s.constraint_graph_edges.clone();

    let mut consensus = ZHCConsensus {
        nodes: Vec::new(),
        committed_blocks: Vec::new(),
        constraint_graph: graph,
        round: s.round,
    };

    // Reconstruct nodes
    for ns in &s.node_states {
        let neighbors = consensus.constraint_graph.neighbors(ns.id);
        let mut known_peers = std::collections::HashMap::new();
        for &nid in &consensus.constraint_graph.nodes {
            if nid != ns.id {
                known_peers.insert(
                    nid,
                    PeerInfo {
                        node_id: nid,
                        state_hash: [0u8; 32],
                        last_seen: 0,
                    },
                );
            }
        }
        consensus.nodes.push(ZHCNode {
            id: ns.id,
            state: ChainState {
                block_height: ns.block_height,
                state_hash: [0u8; 32],
                holonomy: ns.holonomy,
                last_check: 0,
            },
            neighbors,
            transactions: Vec::new(),
            known_peers,
            byzantine: ns.byzantine,
            next_tx_id: ns.next_tx_id,
            next_nonce: ns.next_nonce,
        });
    }

    Some(consensus)
}

fn save_state(consensus: &ZHCConsensus) {
    let json = serialize_state(consensus);
    let path = state_path();
    std::fs::write(&path, json).ok();
}

fn load_state() -> Option<ZHCConsensus> {
    let path = state_path();
    let json = std::fs::read_to_string(&path).ok()?;
    deserialize_state(&json)
}

fn get_state(expected_nodes: usize) -> ZHCConsensus {
    if let Some(state) = load_state() {
        state
    } else {
        let new = ZHCConsensus::new(&(1..=expected_nodes as u64).collect::<Vec<_>>());
        save_state(&new);
        new
    }
}

fn main() {
    let cli = Cli::parse();
    let mut consensus = get_state(5);

    match &cli.command {
        Commands::Init { nodes } => {
            let ids: Vec<u64> = (1..=*nodes as u64).collect();
            consensus = ZHCConsensus::new(&ids);
            let added = consensus.ensure_laman_rigid();
            if !added.is_empty() {
                println!("[auto-rigidity] Added {} edge(s) to satisfy Laman", added.len());
            }
            save_state(&consensus);
            println!("🔮 zhc-chain initialized with {} nodes", nodes);
            println!();
            print_chain_status(&consensus);
        }
        Commands::Status => {
            print_chain_status(&consensus);
        }
        Commands::Propose { from, to, amount } => {
            let tx = match consensus.create_transaction(*from, *to, *amount) {
                Some(tx) => tx,
                None => {
                    eprintln!("❌ Error: Could not create transaction. Node {} not found.", from);
                    std::process::exit(1);
                }
            };
            println!("📝 Transaction: Node {} → Node {} | {:.2} units", from, to, amount);
            let _tx_hash = hex::encode(tx.hash);

            let block = match consensus.propose_block(tx) {
                Some(b) => b,
                None => {
                    eprintln!("❌ Error: Could not propose block.");
                    std::process::exit(1);
                }
            };

            if block.holonomy_check.consensus_reached {
                println!("✅ Block #{} COMMITTED", block.height);
                println!("   Proposer: Node {}", block.proposer);
                println!("   State hash: {}", hex::encode(block.state_hash));
                println!("   Consensus: REACHED (holonomy ≈ 0 on all cycles)");
            } else {
                println!("❌ Block #{} REJECTED", block.height);
                println!("   Proposer: Node {}", block.proposer);
                println!("   Consensus: FAILED — holonomy detected!");
                println!();
                println!("   🚨 Violators:");
                for v in &block.holonomy_check.violators {
                    println!("      Node {} — non-zero holonomy contribution", v);
                }
                println!();
                println!("   Cycle measurements:");
                for (i, h) in block.holonomy_check.cycle_holonomies.iter().enumerate() {
                    let status = if *h < 0.01 { "✅" } else { "🚨" };
                    println!("      {} Cycle {}: holonomy = {:.4}", status, i + 1, h);
                }
            }
            save_state(&consensus);
        }
        Commands::Check => {
            print_consensus_check(&consensus);
        }
        Commands::Byzantine { node, enable } => {
            let prev = consensus
                .nodes
                .iter()
                .find(|n| n.id == *node)
                .map(|n| n.byzantine)
                .unwrap_or(false);

            consensus.set_byzantine(*node, *enable);

            if *enable && !prev {
                println!("⚠️  Node {} is now BYZANTINE", node);
                println!("   This node will modify blocks, producing non-zero holonomy.");
            } else if !*enable && prev {
                println!("✅ Node {} returned to HONEST behavior", node);
            } else if *enable {
                println!("ℹ️  Node {} was already Byzantine", node);
            } else {
                println!("ℹ️  Node {} was already honest", node);
            }

            println!();
            print_consensus_check(&consensus);
            save_state(&consensus);
        }
        Commands::Graph => {
            print_graph(&consensus);
        }
        Commands::Compare => {
            print_comparison();
        }
    }
}

fn print_chain_status(consensus: &ZHCConsensus) {
    let check = consensus.run_consensus_check();

    println!("🔮 zhc-chain status");
    println!("━━━━━━━━━━━━━━━━━━━━");
    println!("  Nodes: {}", check.node_count);
    println!("  Committed blocks: {}", check.committed_blocks);
    println!("  Committed transactions: {}", check.committed_transactions);
    println!();

    if check.node_count > 0 {
        println!("  Nodes:");
        for node in &consensus.nodes {
            let byz = if node.byzantine { " ⚠️ BYZANTINE" } else { "" };
            println!("    Node {} (height: {}, holonomy: {:.4}){}",
                node.id, node.state.block_height, node.state.holonomy, byz);
        }
        println!();
    }

    let cg = &consensus.constraint_graph;
    println!("  Topology: {} nodes, {} edges", cg.v(), cg.e());
    let laman = if check.laman_rigid { "✅ Rigid" } else { "❌ Under-constrained" };
    println!("  Laman rigidity: {} (E={}, 2V-3={})", laman, cg.e(), 2 * cg.v() as i64 - 3);

    if check.byzantine_nodes.is_empty() {
        println!("  Byzantine nodes: none");
    } else {
        println!("  Byzantine nodes: {:?}", check.byzantine_nodes);
    }

    let emergence_status = if check.emergence_anomaly {
        "⚠️ Anomaly"
    } else {
        "✅ Normal"
    };
    println!("  Emergence (β1): {} — {}", check.emergence, emergence_status);
}

fn print_consensus_check(consensus: &ZHCConsensus) {
    let check = consensus.run_consensus_check();

    println!("🔍 Consensus Check");
    println!("━━━━━━━━━━━━━━━━━━━");

    println!("  Network: {} nodes, {} edges, {} fundamental cycles",
        check.node_count,
        consensus.constraint_graph.e(),
        check.cycle_count);

    println!();
    println!("  📐 Constraint Graph:");
    println!("     Nodes: {}", check.node_count);
    println!("     Edges: {}", consensus.constraint_graph.e());
    let laman = if check.laman_rigid { "✅" } else { "❌" };
    println!("     Laman rigidity: {} (E={}, 2V-3={})",
        laman, consensus.constraint_graph.e(), 2 * consensus.constraint_graph.v() as i64 - 3);

    println!();
    println!("  🔄 Cycles ({}):", check.cycle_count);
    for (i, cycle) in check.cycles.iter().enumerate() {
        println!("     Cycle {}: {:?}", i + 1, cycle);
    }

    println!();

    if check.committed_blocks > 0 {
        // Show current node holonomies from latest block info
        let last_block = &consensus.committed_blocks.last().unwrap();
        if last_block.holonomy_check.consensus_reached {
            println!("  ✅ Last block: CONSENSUS REACHED");
        } else {
            println!("  ❌ Last block: CONSENSUS FAILED");
            println!("     Violators: {:?}", last_block.holonomy_check.violators);
            for (i, h) in last_block.holonomy_check.cycle_holonomies.iter().enumerate() {
                println!("     Cycle {} holonomy: {:.4}", i + 1, h);
            }
        }
    } else {
        println!("  📊 No blocks committed yet.");
    }

    println!();
    let emergence_status = if check.emergence_anomaly {
        "⚠️ Anomaly"
    } else {
        "✅ Normal"
    };
    println!("  🧮 Metrics:");
    println!("     Emergence (β1): {} — {}", check.emergence, emergence_status);
    println!("     Laman deficiency: {}", check.laman_deficiency);
    println!("     Byzantine nodes: {}", 
        if check.byzantine_nodes.is_empty() {
            "none".to_string()
        } else {
            format!("{:?}", check.byzantine_nodes)
        });
}

fn print_graph(consensus: &ZHCConsensus) {
    let graph = &consensus.constraint_graph;

    println!("📐 Constraint Graph Topology");
    println!("━━━━━━━━━━━━━━━━━━━━━━━━━━━━━");
    println!();
    println!("  Nodes ({}): {:?}", graph.v(), graph.nodes);
    println!("  Edges ({}): {:?}", graph.e(), graph.edges);
    println!();

    println!("  Adjacency:");
    for &node in &graph.nodes {
        let nbs = graph.neighbors(node);
        println!("    Node {} → {:?}", node, nbs);
    }

    println!();
    let laman = if graph.is_laman_rigid() { "✅ Rigid" } else { "❌ Under-constrained" };
    println!("  Laman rigidity: {} (E={} >= 2*{}-3 = {})",
        laman, graph.e(), graph.v(), 2 * graph.v() as i64 - 3);

    if !graph.is_laman_rigid() {
        println!("  ⚠️  Deficiency: {}", graph.laman_deficiency());
        println!("  💡 Auto-fix needed: add {} edges", graph.laman_deficiency());
    }

    println!();
    println!("  Fundamental cycles:");
    let cycles = graph.fundamental_cycles();
    if cycles.is_empty() {
        println!("    (none — no chords in spanning tree)");
    } else {
        for (i, cycle) in cycles.iter().enumerate() {
            println!("    Cycle {}: {:?}", i + 1, cycle);
        }
    }

    println!();
    println!("  Emergence (β1): {}", graph.emergence());
    if graph.emergence_anomaly() {
        println!("  ⚠️  Emergence anomaly (β1 > V-2 = {})", graph.v() as i64 - 2);
    } else {
        println!("  ✅ Normal emergence");
    }

    // Display as ASCII art
    println!();
    println!("  ASCII Topology:");
    let adj = graph.adjacency_pairs();
    for &(a, b) in &adj {
        println!("    {} --- {}", a, b);
    }
}

fn print_comparison() {
    let comparisons = zhc_vs_pbft_comparison();

    println!("⚖️  ZHC vs PBFT Comparison");
    println!("━━━━━━━━━━━━━━━━━━━━━━━━━━");
    println!();
    println!("  {:<35} | {:<30} | {:<30}", "Metric", "ZHC", "PBFT");
    println!("  {:-<35}-+-{:-<30}-+-{:-<30}", "", "", "");
    for comp in &comparisons {
        println!("  {:<35} | {:<30} | {:<30}", comp.metric, comp.zhc, comp.pbft);
    }
    println!();
    println!("  Key Insight:");
    println!("  ZHC doesn't need 2/3 honest majority. Holonomy measurement detects");
    println!("  ANY Byzantine node in ANY cycle. The threshold is not \"how many nodes");
    println!("  are honest\" but \"is there a clean path around each cycle.\"");
    println!("  This is fundamentally different from PBFT.");
}
