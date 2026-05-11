# Byzantine Fault Handling in ZHC

## Why ZHC Handles Byzantine Nodes Differently

Traditional Byzantine fault tolerance (PBFT, HotStuff, Tendermint) treats Byzantine nodes as participants in a **voting process**. The protocol works if and only if fewer than 1/3 of participants are Byzantine.

ZHC takes a fundamentally different approach: **Byzantine behavior is a topological violation**, not a voting irregularity.

## The ZHC Model

In ZHC, each node in the constraint graph applies a transformation to the block hash:

```
Tᵢ(hash) → new_hash
```

### Honest behavior

An honest node applies the **identity transformation**:

```
T_ᵢ(hash) = hash  ⟹  holonomy contribution = 0
```

The block hash propagates unchanged through honest nodes.

### Byzantine behavior

A Byzantine node applies a **non-identity transformation**:

```
T_ᵢ(hash) = hash ⊕ tx_hash  ⟹  holonomy contribution > 0
```

The block hash is corrupted as it passes through this node.

## Detection Mechanism

### Single Byzantine Node

In a 5-node chain with Node 3 Byzantine:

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

Fundamental cycles that **include** Node 3:
- Cycle [2, 1, 3]: holonomy = 0.55 🚨
- Cycle [3, 1, 4]: holonomy = 0.55 🚨
- Cycle [3, 1, 5]: holonomy = 0.55 🚨

Fundamental cycles that **exclude** Node 3:
- Cycle [2, 1, 4]: holonomy = 0.00 ✅
- Cycle [2, 1, 5]: holonomy = 0.00 ✅
- Cycle [4, 1, 5]: holonomy = 0.00 ✅

**Result**: Node 3 is identified as the violator with 100% accuracy.

### Multiple Byzantine Nodes

With >1 Byzantine node, detection works as long as each instrumented cycle contains exactly one violator. When two Byzantine nodes share a cycle, the combined holonomy is detected but attribution requires cycle intersection analysis.

In the 7-node test with 2 Byzantine nodes (28% of network — below PBFT's 33% but still detected):

```
Consensus: FAILED
Violators: [2, 6] — both identified
```

## The Key Insight

**ZHC does not require an honest majority.** It requires that for each Byzantine node, there exists at least one fundamental cycle through which its violation can be measured without being masked by another Byzantine node.

This means:

| Byzantine nodes | PBFT limit | ZHC limit |
|-----------------|------------|-----------|
| 1 in 5 nodes | ✅ 20% (OK) | ✅ 20% (OK) |
| 2 in 5 nodes | ❌ 40% (FAIL) | ✅ 40% (OK)* |
| 3 in 7 nodes | ❌ 43% (FAIL) | ✅ 43% (OK)* |
| Any f < V | ❌ FAIL if f ≥ V/3 | ✅ OK if clean cycles exist |

*Assuming Byzantine nodes are not co-located on all fundamental cycles simultaneously.

## Recovery

When a Byzantine node returns to honest behavior:

```bash
# Disable Byzantine
zhc-chain byzantine --node 3 --enable false

# Subsequent proposals commit normally
zhc-chain propose --from 4 --to 2 --amount 7
# ✅ Block COMMITTED
```

The protocol requires no view change, no leader election, no reconfiguration. The node simply stops applying non-identity transformations.

## Attack Vectors and Mitigations

### 1. Coordinated Byzantine nodes on same cycles

If two Byzantine nodes are neighbors on the same fundamental cycle, they could coordinate to cancel each other's holonomy. Mitigation: increase graph connectivity so each edge is part of multiple fundamental cycles.

### 2. Eclipse attack

If a Byzantine node isolates an honest node (controls all its neighbors), it can mask violation. Mitigation: the constraint graph should have minimum connectivity 3.

### 3. Sybil attack

ZHC assumes a permissioned or semi-permissioned setting where node identity is bound to some proof mechanism. For fully permissionless settings, combine with PoS or PoW for Sybil resistance, then use ZHC for consensus.

## Summary

ZHC's approach to Byzantine fault tolerance is fundamentally different from voting-based protocols:

1. **Detection is deterministic** — not probabilistic
2. **Identification is exact** — violators are named
3. **No honest majority required** — only clean cycles
4. **Recovery is automatic** — no reconfiguration
5. **Scalable detection** — O(V) message complexity

The graph topology itself provides the invariant. Holonomy is not voted on — it's measured.
