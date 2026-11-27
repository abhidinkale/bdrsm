# Technical Note: Left-Brace Operational Transformation Collapse (BDRSM)

**Core Verified Claim:** *On any Left Brace $(A, +, \circ)$, the specific Operational Transformation $T(b, a) = a^{-1} \circ (a + b)$ satisfies TP1 and TP2 (a reinterpretation of Rump's cycle-set / left-cyclic law, equivalent under argument reversal to Dehornoy's right-cyclic law), corresponds to Rump's set-theoretic Yang–Baxter solution $r$, and collapses via $\delta_{op} = -P + (P \circ op)$ to addition in $(A, +)$.*

* **Project Location:** `/Users/abhidinkale/.gemini/antigravity/scratch/bdrsm`

---

## 1. What BDRSM Actually Does (and Does Not Do)

Early framing of BDRSM overstated its scope as a general coordination-free solution for arbitrary non-Abelian state machines (and compared it directly to leader-based total-order consensus like Raft). An independent review rightly identified why that broader framing does not hold:

1. **Concurrent branches merge by addition, ignoring concurrent order:**
   - Within a **causal chain** ($a$, then $x$), the state is $a \circ x = a + x + ax$, preserving non-Abelian causal order ($a \circ x \neq x \circ a$).
   - Across **concurrent branches** ($a$ on Replica 1, $b$ on Replica 2), the merged state is **$a + b$**—which equals *neither* $a \circ b$ nor $b \circ a$.
   - The convergence of concurrent replicas comes from the commutativity and associativity of $(A, +)$ (the same algebraic reason a replicated counter CRDT converges), not from the brace axiom itself. Indeed, for *any* arbitrary function $f(P, op)$, shipping $f(P, op) - P$ and summing converges identically.
   - **What the brace actually adds:** Unlike an arbitrary nonlinear function $f$, on a Left Brace $(A, +, \circ)$ the sum $a + b$ is algebraically identical to executing a true group-preserving Operational Transformation $a \circ T(b, a)$ that satisfies TP1, TP2, and the Yang–Baxter braid relation.
2. **Undo breaks with causal successors and cannot be safely checked locally:**
   - If Replica 1 executes $a$ (state $a$, $\delta_a = a$) and then $x$ (state $a \circ x$, $\delta_x = \lambda_a(x) = -a + (a \circ x)$), and then attempts to undo $a$ by subtracting $\delta_a$, the resulting state is $(a \circ x) - a = \lambda_a(x) \neq x$.
   - Even if a replica sees no local dependents, **a replica cannot check locally whether an operation is truly a leaf**, because another replica may already have issued a causally dependent operation that is still in flight.
   - Additionally, without tracking an idempotent undo set keyed by target `(sender, seq)`, two replicas concurrently undoing the same op will subtract $\delta_a$ twice.
   - Therefore, additive $-\delta_{op}$ undo is only safe under global quiescence/causal stability with per-op idempotency.
3. **State invariants are not preserved under unbounded `+`:**
   - Because $(A, +)$ is ordinary entrywise addition (mod $2^{64}$), application-level invariants such as idempotent set-to-value, upper/lower bounds, or non-negative balances (e.g., withdrawals or bounded policy rules) break under concurrent additions. This rules out general workflow/policy/ledger applications unless concurrent edits are genuinely intended to sum linearly.
4. **Raft vs. BDRSM is not an apples-to-apples comparison:**
   - Raft enforces a single **global total order** across all writes (including concurrent ones). BDRSM avoids consensus latency precisely because it discards ordering between concurrent operations and merges them via $+$.

---

## 2. Exact Mathematical Identities That Hold

On a **Left Brace** $(A, +, \circ)$ with common identity $0$ and axiom $a \circ (b + c) = (a \circ b) - a + (a \circ c)$:

* **$\lambda$-homomorphism:** $\lambda_a(b) := -a + (a \circ b)$ satisfies $\lambda_a \in \operatorname{Aut}(A, +)$ and $\lambda_{a \circ b} = \lambda_a \circ \lambda_b$.
* **Closed-form OT transform:** $T(b, a) := \lambda_{a^{-1}}(b) = a^{-1} \circ (a + b)$ satisfies:
  * **TP1:** $a \circ T(b, a) = a + b = b \circ T(a, b)$.
  * **TP2 (reinterpretation of the cycle-set / right-cyclic law):** Writing $x \cdot y := T(y, x)$, TP2 becomes $(x \cdot y) \cdot (x \cdot z) = (y \cdot x) \cdot (y \cdot z)$, which is Rump's **cycle-set (left-cyclic) law**; equivalently, writing $c / a := T(c, a)$ gives $(c / a) / (b / a) = (c / b) / (a / b)$, which is Dehornoy's **right-cyclic law** ([arXiv:1403.3019](https://arxiv.org/abs/1403.3019)):
    $$T(T(c, a), T(b, a)) = \lambda_{(a + b)^{-1}}(c) = T(T(c, b), T(a, b)).$$
  * **Yang–Baxter correspondence:** $T$ does not itself satisfy the Yang–Baxter equation; rather, Rump's canonical set-theoretic Yang–Baxter solution $r(x, y) = (\lambda_x(y), \lambda_x(y)^{-1} \circ x \circ y)$ satisfies $r_{12} r_{23} r_{12} = r_{23} r_{12} r_{23}$ and corresponds to $T$ via $r(a, T(b, a)) = (b, T(a, b))$.
* **Differential collapse:** For causal context $P$, local op $op$, differential $\delta_{op} = \lambda_P(op) = -P + (P \circ op)$, and remote state $S$ (concurrent delta $\Delta = P^{-1} \circ S$):
  $$S \circ T(op, \Delta) = S + \delta_{op}.$$

### Concrete Realizations Tested
Any Jacobson radical ring $(N, +, \cdot)$ forms a two-sided brace via $X \circ Y = X + Y + XY$:
* `UT16Mod64` ($UT_{16}(\mathbb{Z}/2^{64}\mathbb{Z})$, 120 strictly upper-triangular `u64` entries).
* `MatrixJet8Mod64` & `MatrixJet8F64` ($I + t M_8[t]/(t^4)$).

---

## 3. Verified Implementation & Honest Benchmark Interpretation

All code is in `/Users/abhidinkale/.gemini/antigravity/scratch/bdrsm` (`src/brace.rs`, `src/protocol.rs`, `src/baselines.rs`, `src/simulator.rs`, `src/net_demo.rs`, `src/main.rs`).

| Check (`cargo test --release && cargo run --release`) | Observed Output | Honest Interpretation |
| --- | --- | --- |
| Algebraic axiom suite (`UT16Mod64`, `MatrixJet8Mod64`) | **PASS** (2,000 trials) | Confirms the Left Brace, TP1, TP2, YBE, and collapse identities hold identically. |
| Causal BDRSM vs. Yang–Baxter OT Oracle (64 replicas, $10^5$ DAGs) | **100,000 / 100,000 (100.000%)** | Confirms implementation correctness of the algebraic identity `S + δ == S ∘ T(op, Δ)`. |
| Out-of-order immediate mutual SEC (64 replicas) | **100,000 / 100,000 (100.000%)** | Expected from commutativity/associativity of $(A, +)$ (without DVV buffering, `99,533 / 100,000` matched the causal-OT reference due to causal-gap writes). |
| BDRSM manifold check ($\det(I+S) \neq 1$) | **0 violations** | Automatic for strictly upper-triangular $X$ since $\det(I + X) \equiv 1$. |
| Naive $GL_{16}(\mathbb{R})$ delta / Heuristic OT baselines | **51.8%** / **100.0%** failure | Shows those broken baselines fail, not that BDRSM preserves concurrent order. |
| `MatrixJet8F64` vs. `MatrixJet8Mod64` ($10^5$ ops) | `2.018e-12` drift vs. **0 drift** | Demonstrates IEEE-754 reassociation drift vs. exact modular arithmetic. |
| Write/merge latency vs. Raft WAN / DAG replay | `1.67 µs` / `0.25 µs` (`0.08 µs` at $\|H\|=10^6$) | Reflects $O(1)$ additive accumulation; Raft (`223.2 ms`) solves total-order consensus, which is a strictly stronger problem. |
| Live async TCP cluster (8 nodes, 80 concurrent ops + quiescent leaf undo) | **PASS** | Verifies wire protocol, DVV causal buffering, and semantic undo under global quiescence across real OS sockets. |

---

## 4. When Is This Actually Useful?

BDRSM is useful only in specialized workloads where:
1. Operations along a single causal lineage compose via a non-Abelian brace product ($\circ$), **and**
2. Concurrent branches from independent replicas are **intentionally defined** to merge additively via $a + b$ (e.g., additive accumulation of causal operator perturbations or linear-additive brace differentials where $a + b$ is the desired semantics), **and**
3. Undo is only needed under global quiescence/causal stability (since leaf status cannot be verified locally) with per-op idempotency.
