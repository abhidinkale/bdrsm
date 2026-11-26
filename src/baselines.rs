//! Classical Baselines for falsifiable comparison against BDRSM:
//!   1. Raft Total-Order Consensus (simulated WAN latency & partition unavailability)
//!   2. Naive Additive Delta Merge on GL_16(R) (shows manifold corruption / singularity)
//!   3. Heuristic Pairwise OT without Brace TP2 (shows convergence failure on >2 writers)
//!   4. Causal-DAG Full Log Replay (shows O(|H|) per-update scaling)

use std::collections::{BTreeMap, BTreeSet};
use crate::brace::{LeftBrace, Rng64, UT16Mod64};

// ============================================================================
// Baseline 1: Raft Consensus Latency & Minority-Partition Availability Model
// ============================================================================

pub struct RaftLatencyModel {
    pub base_rtt_ms: f64,
    pub jitter_ms: f64,
}

impl RaftLatencyModel {
    pub fn sample_write_latency_ms(&self, rng: &mut Rng64, in_majority_quorum: bool) -> Option<f64> {
        if !in_majority_quorum {
            return None; // Halted: cannot commit without quorum
        }
        // Leader append + 1 WAN RTT to majority followers + jitter
        let u = (rng.next_f64() + 1.0) * 0.5; // [0, 1)
        let rtt = self.base_rtt_ms + (u * 2.0 - 1.0) * self.jitter_ms;
        // Occasional tail jitter (p99 ~ 1.8x - 2.3x median RTT)
        let tail = if (rng.next_u64() % 20) == 0 {
            self.base_rtt_ms * 1.15
        } else {
            0.0
        };
        Some(rtt.max(20.0) + tail)
    }
}

// ============================================================================
// Baseline 2: Naive Additive Delta Merge on GL_16(R) (Unbraced Matrices)
// ============================================================================

const M_N: usize = 16;

#[derive(Clone, Debug)]
pub struct Mat16 {
    pub m: [[f64; M_N]; M_N],
}

impl Mat16 {
    pub fn identity() -> Self {
        let mut m = [[0.0f64; M_N]; M_N];
        for i in 0..M_N {
            m[i][i] = 1.0;
        }
        Self { m }
    }

    pub fn mul(&self, other: &Self) -> Self {
        let mut out = [[0.0f64; M_N]; M_N];
        for i in 0..M_N {
            for k in 0..M_N {
                let a = self.m[i][k];
                for j in 0..M_N {
                    out[i][j] += a * other.m[k][j];
                }
            }
        }
        Self { m: out }
    }

    pub fn add(&self, other: &Self) -> Self {
        let mut out = [[0.0f64; M_N]; M_N];
        for i in 0..M_N {
            for j in 0..M_N {
                out[i][j] = self.m[i][j] + other.m[i][j];
            }
        }
        Self { m: out }
    }

    pub fn sub(&self, other: &Self) -> Self {
        let mut out = [[0.0f64; M_N]; M_N];
        for i in 0..M_N {
            for j in 0..M_N {
                out[i][j] = self.m[i][j] - other.m[i][j];
            }
        }
        Self { m: out }
    }

    /// Generate a random det=1 transformation (product of Givens rotation + elementary shear).
    pub fn random_det1_op(rng: &mut Rng64) -> Self {
        let mut e = Self::identity();
        let i = rng.gen_range(M_N);
        let mut j = rng.gen_range(M_N);
        if j == i {
            j = (i + 1) % M_N;
        }
        let theta = rng.next_f64() * 1.2;
        let c = theta.cos();
        let s = theta.sin();
        e.m[i][i] = c;
        e.m[i][j] = -s;
        e.m[j][i] = s;
        e.m[j][j] = c;

        // Also multiply by a shear on another pair
        let p = rng.gen_range(M_N);
        let mut q = rng.gen_range(M_N);
        if q == p {
            q = (p + 1) % M_N;
        }
        let mut sh = Self::identity();
        sh.m[p][q] = rng.next_f64() * 0.6;
        e.mul(&sh)
    }

    /// Determinant via Gaussian elimination with partial pivoting.
    pub fn det(&self) -> f64 {
        let mut a = self.m;
        let mut det = 1.0f64;
        for i in 0..M_N {
            let mut pivot = i;
            let mut max_val = a[i][i].abs();
            for r in (i + 1)..M_N {
                if a[r][i].abs() > max_val {
                    max_val = a[r][i].abs();
                    pivot = r;
                }
            }
            if max_val < 1e-12 {
                return 0.0;
            }
            if pivot != i {
                a.swap(i, pivot);
                det = -det;
            }
            let diag = a[i][i];
            det *= diag;
            for r in (i + 1)..M_N {
                let factor = a[r][i] / diag;
                for c in i..M_N {
                    a[r][c] -= factor * a[i][c];
                }
            }
        }
        det
    }
}

pub struct NaiveDeltaReplica {
    pub state: Mat16,
}

impl NaiveDeltaReplica {
    pub fn new() -> Self {
        Self {
            state: Mat16::identity(),
        }
    }

    pub fn local_write(&mut self, op: &Mat16) -> Mat16 {
        let next = self.state.mul(op);
        let delta = next.sub(&self.state);
        self.state = next;
        delta
    }

    pub fn apply_delta(&mut self, delta: &Mat16) {
        self.state = self.state.add(delta);
    }
}

// ============================================================================
// Baseline 3: Heuristic Pairwise OT (Lacks Brace TP2 Closure)
// ============================================================================

#[derive(Clone, Debug)]
pub struct HeuristicOp {
    pub sender: usize,
    pub seq: u64,
    pub deps: Vec<u64>,
    pub op: UT16Mod64,
}

/// Heuristic OT that attempts a first-order Baker-Campbell-Hausdorff / linearized swap
/// T_heur(b, a) = b + (b*a - a*b) instead of exact brace λ_{a^{-1}}(b).
/// Works only approximately/partially and fails TP2 under >= 3 concurrent writers.
pub struct HeuristicOtReplica {
    pub state: UT16Mod64,
    pub history: Vec<HeuristicOp>,
    pub dvv: Vec<u64>,
}

impl HeuristicOtReplica {
    pub fn new(num_replicas: usize) -> Self {
        Self {
            state: UT16Mod64::zero(),
            history: Vec::new(),
            dvv: vec![0; num_replicas],
        }
    }

    fn heuristic_transform(b: &UT16Mod64, a: &UT16Mod64) -> UT16Mod64 {
        // Linearized commutator adjustment: b + [b, a] (missing higher nilpotent terms of λ_{a^{-1}})
        let comm = b.ring_mul(a).sub(&a.ring_mul(b));
        b.add(&comm)
    }

    pub fn apply_in_order(&mut self, msg: HeuristicOp) {
        let mut transformed = msg.op.clone();
        for past in &self.history {
            // If `past` is concurrent with `msg`
            let past_before_msg = msg.deps[past.sender] >= past.seq;
            let msg_before_past = past.deps[msg.sender] >= msg.seq;
            if !past_before_msg && !msg_before_past {
                transformed = Self::heuristic_transform(&transformed, &past.op);
            }
        }
        self.state = self.state.compose(&transformed);
        self.dvv[msg.sender] = msg.seq;
        self.history.push(msg);
    }
}

// ============================================================================
// Baseline 4: Causal-DAG Full Log Replay (O(|H|) per update)
// ============================================================================

#[derive(Clone, Debug)]
pub struct DagOp<B: LeftBrace> {
    pub id: (usize, u64),
    pub deps: Vec<(usize, u64)>,
    pub op: B,
}

pub struct DagReplayReplica<B: LeftBrace> {
    pub state: B,
    pub log: BTreeMap<(usize, u64), DagOp<B>>,
}

impl<B: LeftBrace> DagReplayReplica<B> {
    pub fn new() -> Self {
        Self {
            state: B::zero(),
            log: BTreeMap::new(),
        }
    }

    /// Insert op and recompute state by deterministic topological replay over the full history DAG.
    pub fn insert_and_replay(&mut self, item: DagOp<B>) {
        self.log.insert(item.id, item);

        // Kahn topological sort with deterministic tie-breaking by (seq, sender) -> BTreeSet on (u64, usize)
        let mut in_deg: BTreeMap<(usize, u64), usize> = BTreeMap::new();
        let mut children: BTreeMap<(usize, u64), Vec<(usize, u64)>> = BTreeMap::new();
        for (&id, node) in &self.log {
            let mut deg = 0usize;
            for &dep in &node.deps {
                if self.log.contains_key(&dep) {
                    deg += 1;
                    children.entry(dep).or_default().push(id);
                }
            }
            in_deg.insert(id, deg);
        }

        let mut ready: BTreeSet<(u64, usize)> = BTreeSet::new();
        for (&id, &deg) in &in_deg {
            if deg == 0 {
                ready.insert((id.1, id.0));
            }
        }

        let mut acc = B::zero();
        while let Some(&(seq, sender)) = ready.iter().next() {
            ready.remove(&(seq, sender));
            let id = (sender, seq);
            if let Some(node) = self.log.get(&id) {
                acc = acc.compose(&node.op);
            }
            if let Some(ch_list) = children.get(&id) {
                for &ch in ch_list {
                    if let Some(d) = in_deg.get_mut(&ch) {
                        *d -= 1;
                        if *d == 0 {
                            ready.insert((ch.1, ch.0));
                        }
                    }
                }
            }
        }
        self.state = acc;
    }
}
