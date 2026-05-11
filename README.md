# 🔮 zhc-chain — Blockchain Without Voting

**Zero Holonomy Consensus (ZHC)** is a proof-of-concept blockchain consensus mechanism that replaces voting (PBFT, PoW, PoS) with **graph topology measurement**.

Instead of asking "do 2/3 of nodes agree?", ZHC asks "is there a clean path around every cycle in the constraint graph?"

## The Core Idea

Traditional consensus is **probabilistic** and **threshold-based**:

| Mechanism | Requirement | Weakness |
|-----------|------------|----------|
| PoW | 51% hashrate | Energy waste, centralization |
| PoS | 51% stake | Rich get richer |
| PBFT | 2/3 honest (f < V/3) | Requires supermajority |

ZHC is **deterministic** and **topology-based**:

> **Any Byzantine node in any cycle can be detected** as long as a clean path exists through honest nodes. No voting needed.

## How ZHC Works

1. **Nodes form a constraint graph** — each transaction propagates through the topology
2. **Each node applies a transformation** to the block hash:
   - Honest nodes: identity transformation (holonomy = 0)
   - Byzantine nodes: non-identity transformation (holonomy > 0)
3. **Fundamental cycles** are enumerated via spanning tree + chord edges
4. **Holonomy** is measured around each cycle — the sum of deviations from identity
5. **Block is committed** when all cycles show holonomy ≈ 0
6. **Byzantine nodes** are identified by their per-node holonomy contribution

## Quick Start

```bash
# Build
cargo build --release

# Init a 5-node chain
cargo run -- init --nodes 5

# Propose transactions (normal operation)
cargo run -- propose --from 1 --to 3 --amount 10
cargo run -- propose --from 2 --to 4 --amount 5

# Check consensus state
cargo run -- check

# Enable a Byzantine node
cargo run -- byzantine --node 3 --enable

# Byzantine node tries to cheat — gets detected
cargo run -- propose --from 3 --to 1 --amount 100

# Visualize the constraint graph
cargo run -- graph

# Compare ZHC vs PBFT
cargo run -- compare
```

## Demo Scenario

```bash
# 1. Init cluster
zhc-chain init --nodes 5

# 2. Check initial state — all at genesis, holonomy = 0
zhc-chain check

# 3. Normal operation — issue transactions, they get committed
zhc-chain propose --from 1 --to 3 --amount 10
zhc-chain propose --from 2 --to 4 --amount 5
zhc-chain check   # Shows consensus

# 4. Byzantine node — enable cheating on node 3
zhc-chain byzantine --node 3 --enable
zhc-chain propose --from 3 --to 1 --amount 100

# 5. Check — detects holonomy violation on cycles involving node 3
zhc-chain check
# ZHC identifies node 3 as violator
```

## CLI Commands

| Command | Description |
|---------|-------------|
| `init --nodes N` | Create a new N-node chain |
| `status` | Show chain state, consensus, topology |
| `propose --from X --to Y --amount Z` | Propose a transaction |
| `check` | Run consensus check, show measurements |
| `byzantine --node X --enable` | Enable/disable Byzantine behavior |
| `graph` | Show constraint graph topology |
| `compare` | ZHC vs PBFT comparison |

## Architecture

```
zhc-chain/
├── src/
│   ├── lib.rs       # Core ZHC library (types, consensus, constraint graph)
│   ├── tests.rs     # Tests (14 tests)
│   └── main.rs      # CLI binary
├── docs/
│   ├── HOW-IT-WORKS.md   # Detailed walkthrough
│   ├── COMPARISON.md     # ZHC vs existing consensus
│   └── BYZANTINE.md      # Byzantine fault handling
├── Cargo.toml
└── README.md
```

## Mathematics

- **Holonomy**: sum around each cycle of |T_i(hash) - identity|, normalized
- **Laman rigidity**: E ≥ 2V-3 for the constraint graph; auto-extends if under-constrained
- **Emergence (β₁)**: E - V + C; β₁ > V-2 flags coordination anomalies
- **Fundamental cycles**: enumerated via spanning tree + chord detection

## Key Insight

**ZHC doesn't need 2/3 honest majority.** Holonomy measurement detects ANY Byzantine node in ANY cycle. The threshold is not "how many nodes are honest" but "is there a clean path around each cycle." This is fundamentally different from PBFT.

## License

MIT
