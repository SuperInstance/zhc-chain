# How ZHC Works — Detailed Walkthrough

## Overview

Zero Holonomy Consensus (ZHC) is a graph-theoretic approach to blockchain consensus. It replaces voting (used in PBFT, Tendermint, HotStuff) with **holonomy measurement** over a constraint graph of connected nodes.

## Step-by-step

### 1. Constraint Graph Formation

When a chain is initialized with N nodes, a constraint graph is formed:

```
    1 --- 2
    |\   /|
    | X / |
    |/ \  |
    3 --- 4
     \   /
      \ /
       5
```

Each edge represents a communication channel. The graph must satisfy **Laman rigidity** (E ≥ 2V-3) to ensure sufficient redundancy for consensus.

For 5 nodes:
- V = 5
- Minimum E = 2(5) - 3 = 7
- Our graph has E = 10 (fully connected)

### 2. Transaction Proposal

When a node proposes a block:

```
Node 1 creates Transaction T:
  - from: 1
  - to: 3
  - amount: 10
  - hash: blake3(id || from || to || amount || nonce)
```

The block hash is computed from the transaction hash and round number.

### 3. Broadcasting

The proposal is broadcast to all neighbors in the constraint graph. Each neighbor independently recomputes the block hash and applies its transformation.

### 4. Holonomy Measurement

For each fundamental cycle in the graph, the system computes:

```
Holonomy = Σ |Tᵢ(hash) - hash| / 256
```

Where:
- **Tᵢ** is the transformation applied by node i
- **Honest node**: T(hash) = hash (identity, contributes 0)
- **Byzantine node**: T(hash) ≠ hash (non-identity, contributes > 0)

#### Example: 5-node chain with Node 3 Byzantine

Fundamental cycles (from spanning tree rooted at 1):

```
Cycle 1: [2, 1, 3]  → holonomy = 0.55 (Node 3 in cycle)
Cycle 2: [2, 1, 4]  → holonomy = 0.00 (no Byzantine)
Cycle 3: [2, 1, 5]  → holonomy = 0.00 (no Byzantine)
Cycle 4: [3, 1, 4]  → holonomy = 0.55 (Node 3 in cycle)
Cycle 5: [3, 1, 5]  → holonomy = 0.55 (Node 3 in cycle)
Cycle 6: [4, 1, 5]  → holonomy = 0.00 (no Byzantine)
```

**Node 3 is identified as the violator** because:
- It appears in cycles 1, 4, 5 (all show non-zero holonomy)
- It does NOT appear in cycles 2, 3, 6 (all show zero holonomy)

### 5. Commitment

A block is committed if and only if ALL fundamental cycles show holonomy ≈ 0 (within epsilon = 0.01).

If any cycle shows non-zero holonomy, the block is **rejected**, and the violator(s) are identified.

### 6. Byzantine Recovery

When a Byzantine node returns to honest behavior, subsequent proposals pass consensus again:

```
1. Node 3 Byzantine → proposals from Node 3 REJECTED
2. Node 3 set to honest → subsequent proposals COMMITTED
```

## Laman Rigidity

Laman's theorem states that a graph is **minimally rigid** in 2D when E = 2V - 3. For consensus:

- **Under-constrained** (E < 2V-3): Not enough redundancy to detect all Byzantine behavior — edges are auto-added
- **Exactly rigid** (E = 2V-3): Minimum redundancy — cycles exist but efficiency is maximal
- **Over-constrained** (E > 2V-3): More redundancy — more cycles provides stronger Byzantine detection

## Emergence (β₁)

β₁ = E - V + C (where C = connected components)

- β₁ = 0: Tree topology — no redundancy, Byzantine behavior undetectable
- β₁ > 0: Cycles exist — Byzantine detection possible
- β₁ > V - 2: Rich connectivity — coordination anomalies detectable

## ASCII Topology

For a 5-node fully-connected graph:

```
     2
   / | \
 1---+---3
 |\  |  /|
 | \ | / |
 |  \|/  |
 4---+---5
```

For a 7-node chain with cycle topology:

```
  1---2---3
 / \ / \ / \
4---5---6---7
```

## Key Properties

| Property | Value |
|----------|-------|
| Byzantine detection | Exact per-node identification |
| Consensus model | Deterministic (not probabilistic) |
| Message complexity | O(E) ≈ O(V) |
| Finality | Immediate (holonomy check passes) |
| Fault tolerance | Any f < V (if clean cycle exists) |
