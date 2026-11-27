# BDRSM: Brace-Differential Replicated State Machines

**Empirical Note & Scope:** On any **Left Brace** $(A, +, \circ)$ satisfying $a \circ (b + c) = (a \circ b) - a + (a \circ c)$, the Operational Transformation $T(b, a) = a^{-1} \circ (a + b)$ automatically satisfies **TP1** and **TP2** (a reinterpretation of Rump's cycle-set / left-cyclic law $(x \cdot y) \cdot (x \cdot z) = (y \cdot x) \cdot (y \cdot z)$ for $x \cdot y := T(y, x)$, equivalent under argument reversal to Dehornoy's right-cyclic law, [arXiv:1403.3019](https://arxiv.org/abs/1403.3019)), corresponds to Rump's set-theoretic Yang–Baxter solution $r$, and collapses via $\delta_{op} = -P + (P \circ op)$ to addition in $(A, +)$.

## Exact Scope & Limitations

- **What is preserved:** Order-sensitive non-Abelian composition ($a \circ x \neq x \circ a$) is preserved **along causal chains**.
- **How concurrent branches merge:** Concurrent operations $a$ and $b$ merge to **$a + b$** in $(A, +)$—not $a \circ b$ or $b \circ a$. Convergence across concurrent replicas comes from the commutativity and associativity of $(A, +)$ (analogous to an additive matrix counter CRDT), while the Left Brace supplies the algebraic correspondence showing that $a + b$ equals applying $a \circ T(b, a)$.
- **Undo scope:** Subtracting $-\delta_{op}$ cleanly reverts an operation only if *no* replica anywhere has issued a causally dependent operation—and **whether an operation is a leaf cannot be checked locally**, because a remote replica may already have issued a dependent operation still in flight. Concurrent undos also require per-op idempotency to avoid double subtraction.
- **Invariant scope:** Because $(A, +)$ is unbounded Abelian addition (mod $2^{64}$), application invariants such as bounds, idempotent assignments, or non-negative balances are not enforced automatically across concurrent writes.

## Project Layout

- `src/brace.rs` — `LeftBrace` trait, `UT16Mod64`, `MatrixJet8F64` / `MatrixJet8Mod64`, and algebraic axiom verifier.
- `src/protocol.rs` — `BdrsmReplica` (with Dotted Version Vectors, causal delivery buffer, and non-local-safe undo helper) and `YangBaxterOtOracle`.
- `src/baselines.rs` — Raft latency/partition model, Naive $GL_{16}(\mathbb{R})$ additive delta merge, Heuristic pairwise OT, and Causal-DAG log replay.
- `src/simulator.rs` — 100,000 adversarial causal DAGs across 64 replicas, partition/drop/duplication stress test, IEEE-754 float64 drift check, and history scaling benchmark.
- `src/net_demo.rs` — Live 8-replica multi-threaded asynchronous TCP socket cluster.

## Run Tests & Benchmarks

```bash
cargo test --release
cargo run --release
```
