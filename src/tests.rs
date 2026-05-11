use super::*;

#[test]
fn test_5_node_clean_chain_reaches_consensus() {
    let mut consensus = ZHCConsensus::default_network();

    // Check initial state — all at genesis, holonomy = 0
    let check = consensus.run_consensus_check();
    assert_eq!(check.node_count, 5);
    assert_eq!(check.committed_blocks, 0);

    // Normal operation — issue transactions, they get committed
    let tx1 = consensus.create_transaction(1, 3, 10.0).unwrap();
    let block1 = consensus.propose_block(tx1).unwrap();
    assert!(block1.holonomy_check.consensus_reached, "Clean chain should reach consensus");
    assert_eq!(consensus.committed_blocks.len(), 1);

    let tx2 = consensus.create_transaction(2, 4, 5.0).unwrap();
    let block2 = consensus.propose_block(tx2).unwrap();
    assert!(block2.holonomy_check.consensus_reached, "Second block should also reach consensus");
    assert_eq!(consensus.committed_blocks.len(), 2);

    // All nodes should have holonomy ≈ 0
    for node in &consensus.nodes {
        assert!(node.state.holonomy < 0.01, "Node {} has non-zero holonomy: {}", node.id, node.state.holonomy);
    }
}

#[test]
fn test_byzantine_node_detected_in_5_node_chain() {
    let mut consensus = ZHCConsensus::default_network();

    // Normal transaction first
    let tx1 = consensus.create_transaction(1, 3, 10.0).unwrap();
    let block1 = consensus.propose_block(tx1).unwrap();
    assert!(block1.holonomy_check.consensus_reached);

    // Enable Byzantine on node 3
    consensus.set_byzantine(3, true);

    // Node 3 tries to propose a transaction (Byzantine modifies block)
    let tx2 = consensus.create_transaction(3, 1, 100.0).unwrap();
    let block2 = consensus.propose_block(tx2).unwrap();

    // Should detect non-zero holonomy on cycles involving node 3
    assert!(!block2.holonomy_check.consensus_reached,
        "Byzantine node should prevent consensus");
    assert!(block2.holonomy_check.violators.contains(&3),
        "Node 3 should be identified as violator in {:?}",
        block2.holonomy_check.violators);
    assert!(block2.holonomy_check.cycle_holonomies.iter().any(|h| *h > 0.01),
        "Some cycles should show non-zero holonomy");
}

#[test]
fn test_byzantine_node_detected_in_7_node_chain() {
    let mut consensus = ZHCConsensus::new(&[1, 2, 3, 4, 5, 6, 7]);

    // Normal transaction first
    let tx1 = consensus.create_transaction(1, 3, 10.0).unwrap();
    let block1 = consensus.propose_block(tx1).unwrap();
    assert!(block1.holonomy_check.consensus_reached);

    // Enable Byzantine on node 5
    consensus.set_byzantine(5, true);

    // Node 5 proposes a transaction (tampered)
    let tx2 = consensus.create_transaction(5, 2, 50.0).unwrap();
    let block2 = consensus.propose_block(tx2).unwrap();

    // Should detect violation
    assert!(!block2.holonomy_check.consensus_reached,
        "7-node chain with 1 Byzantine should fail consensus");
    assert!(block2.holonomy_check.violators.contains(&5),
        "Node 5 should be identified as violator");
}

#[test]
fn test_laman_check_fails_for_under_constrained() {
    // 3 nodes with only 1 edge — should fail Laman check
    let mut graph = ConstraintGraph::new();
    graph.nodes = vec![1, 2, 3];
    graph.edges = vec![(1, 2)];

    assert!(!graph.is_laman_rigid(), "3 nodes with 1 edge should NOT be Laman rigid");
    assert_eq!(graph.laman_deficiency(), 2); // 2*3-3 - 1 = 3 - 1 = 2
}

#[test]
fn test_under_constrained_graph_auto_extended() {
    let mut graph = ConstraintGraph::new();
    graph.nodes = vec![1, 2, 3];
    graph.edges = vec![(1, 2)];

    assert!(!graph.is_laman_rigid());

    let added = graph.ensure_rigid();
    assert!(!added.is_empty(), "Should add edges to make graph rigid");
    assert!(graph.is_laman_rigid(), "After auto-extension, graph should be Laman rigid");
}

#[test]
fn test_fundamental_cycles_computed() {
    let graph = ConstraintGraph::from_nodes(&[1, 2, 3]);
    let cycles = graph.fundamental_cycles();

    // With 3 fully connected, there should be at least 1 fundamental cycle
    // Actually from_nodes creates a triangle for 3 nodes, V=3, E=3
    // Fundamental cycles = E - V + 1 = 1 cycle for connected graph
    assert!(!cycles.is_empty(), "Should find at least 1 fundamental cycle");
}

#[test]
fn test_emergence_metric() {
    let graph = ConstraintGraph::from_nodes(&[1, 2, 3, 4, 5]);
    let emergence = graph.emergence();
    // For a connected graph: β1 = E - V + 1
    // With from_nodes, 5 nodes get extra edges for Laman rigidity
    // So β1 should be >= 1
    assert!(emergence >= 0, "Emergence should be non-negative");
}

#[test]
fn test_byzantine_node_clean_returns_to_consensus() {
    let mut consensus = ZHCConsensus::default_network();

    // Normal operation
    let tx1 = consensus.create_transaction(1, 3, 10.0).unwrap();
    let block1 = consensus.propose_block(tx1).unwrap();
    assert!(block1.holonomy_check.consensus_reached);

    // Byzantine attack
    consensus.set_byzantine(3, true);
    let tx2 = consensus.create_transaction(3, 1, 100.0).unwrap();
    let block2 = consensus.propose_block(tx2).unwrap();
    assert!(!block2.holonomy_check.consensus_reached);

    // Disable Byzantine — should return to consensus
    consensus.set_byzantine(3, false);
    let tx3 = consensus.create_transaction(4, 2, 7.0).unwrap();
    let block3 = consensus.propose_block(tx3).unwrap();
    assert!(block3.holonomy_check.consensus_reached,
        "After disabling Byzantine, chain should return to consensus");
}

#[test]
fn test_multiple_byzantine_nodes() {
    let mut consensus = ZHCConsensus::new(&[1, 2, 3, 4, 5, 6, 7]);

    // Normal transaction
    let tx1 = consensus.create_transaction(1, 3, 10.0).unwrap();
    consensus.propose_block(tx1);

    // Enable Byzantine on TWO nodes
    consensus.set_byzantine(2, true);
    consensus.set_byzantine(6, true);

    let tx2 = consensus.create_transaction(2, 5, 20.0).unwrap();
    let block = consensus.propose_block(tx2).unwrap();

    // Even with 2 Byzantine nodes (≈28%), consensus should fail
    assert!(!block.holonomy_check.consensus_reached,
        "Chain with 2 Byzantine nodes (28%) should fail consensus");
    assert!(block.holonomy_check.violators.contains(&2),
        "Node 2 should be identified");
    assert!(block.holonomy_check.violators.contains(&6),
        "Node 6 should be identified");
}

#[test]
fn test_transaction_creation() {
    let mut consensus = ZHCConsensus::default_network();
    let tx = consensus.create_transaction(1, 3, 10.0).unwrap();

    assert_eq!(tx.from, 1);
    assert_eq!(tx.to, 3);
    assert_eq!(tx.amount, 10.0);
    assert_eq!(tx.nonce, 1);
    assert!(tx.hash != [0u8; 32], "Hash should be non-zero");
}

#[test]
fn test_constraint_graph_creation() {
    let graph = ConstraintGraph::from_nodes(&[1, 2, 3, 4, 5]);
    assert_eq!(graph.v(), 5);
    assert!(graph.e() >= 2 * 5 - 3, "E should be >= 2V-3 for rigidity");
    assert!(graph.is_laman_rigid(), "Default 5-node graph should be Laman rigid");
}

#[test]
fn test_holonomy_zero_for_honest() {
    let mut consensus = ZHCConsensus::default_network();

    let tx = consensus.create_transaction(1, 2, 10.0).unwrap();
    let block = consensus.propose_block(tx).unwrap();

    assert!(block.holonomy_check.consensus_reached);
    for (_, h) in &block.holonomy_check.node_holonomies {
        assert!(*h < 0.01, "All honest nodes should have near-zero holonomy");
    }
}

#[test]
fn test_comparison_metrics() {
    let comparisons = zhc_vs_pbft_comparison();
    assert!(comparisons.len() >= 8, "Should have at least 8 comparison metrics");
    assert!(comparisons.iter().any(|c| c.metric.contains("Byzantine")),
        "Should mention Byzantine tolerance");
}

#[test]
fn test_byzantine_transformation_different() {
    let mut consensus = ZHCConsensus::default_network();
    let tx = consensus.create_transaction(1, 3, 10.0).unwrap();
    let hash = [0xAB; 32];

    let transformed = consensus.byzantine_transform(&hash, &tx);
    assert_ne!(hash, transformed, "Byzantine transform should modify hash");

    let distance = consensus.hash_distance(&hash, &transformed);
    assert!(distance > 0.0, "Distance should be > 0 for modified hash");
}
