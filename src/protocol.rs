//! BDRSM Replica Protocol (with Dotted Version Vector deduplication & causal buffering)
//! and Explicit Yang-Baxter OT Reference Oracle.

use std::collections::BTreeSet;
use crate::brace::LeftBrace;

#[derive(Clone, Debug)]
pub struct BdrsmWireMsg<B: LeftBrace> {
    pub sender: usize,
    pub seq: u64,
    pub deps: Vec<u64>,
    pub delta: B,
}

/// Coordination-free BDRSM Replica.
/// Supports both:
///   - `causal_delivery = false`: Immediate O(1) apply (Strong Eventual Consistency even under arbitrary reordering)
///   - `causal_delivery = true`: Causal buffer via DVV (guarantees exact Yang-Baxter OT equivalence at every intermediate step)
#[derive(Clone, Debug)]
pub struct BdrsmReplica<B: LeftBrace> {
    pub id: usize,
    #[allow(dead_code)]
    pub num_replicas: usize,
    pub state: B,
    pub dvv: Vec<u64>,          // contiguous causal prefix seen per replica
    seen_ooo: Vec<BTreeSet<u64>>, // out-of-order seqs > dvv[r] for exact deduplication
    buf: Vec<BdrsmWireMsg<B>>,
    pub causal_delivery: bool,
    pub applied_ops: usize,
    pub duplicates_dropped: usize,
}

impl<B: LeftBrace> BdrsmReplica<B> {
    pub fn new(id: usize, num_replicas: usize, causal_delivery: bool) -> Self {
        Self {
            id,
            num_replicas,
            state: B::zero(),
            dvv: vec![0; num_replicas],
            seen_ooo: vec![BTreeSet::new(); num_replicas],
            buf: Vec::new(),
            causal_delivery,
            applied_ops: 0,
            duplicates_dropped: 0,
        }
    }

    /// Execute a local non-Abelian write `op` in O(1) (0 RTT, lock-free).
    pub fn local_write(&mut self, op: &B) -> BdrsmWireMsg<B> {
        let delta = B::brace_differential(&self.state, op);
        self.state = self.state.compose(op);
        self.dvv[self.id] += 1;
        self.applied_ops += 1;
        BdrsmWireMsg {
            sender: self.id,
            seq: self.dvv[self.id],
            deps: self.dvv.clone(),
            delta,
        }
    }

    /// Additive undo of a previously broadcast `delta` by broadcasting `-delta` in (A, +).
    /// Safe ONLY under global quiescence/causal stability on a leaf operation (no causal
    /// dependents anywhere in the cluster, which cannot be verified locally) and with
    /// per-operation idempotency if multiple replicas could trigger undo.
    pub fn local_undo(&mut self, original_delta: &B) -> BdrsmWireMsg<B> {
        let undo_delta = original_delta.neg();
        self.state = self.state.add(&undo_delta);
        self.dvv[self.id] += 1;
        self.applied_ops += 1;
        BdrsmWireMsg {
            sender: self.id,
            seq: self.dvv[self.id],
            deps: self.dvv.clone(),
            delta: undo_delta,
        }
    }

    #[inline]
    fn is_duplicate(&self, sender: usize, seq: u64) -> bool {
        seq <= self.dvv[sender] || self.seen_ooo[sender].contains(&seq)
    }

    fn mark_seen(&mut self, sender: usize, seq: u64) {
        if seq == self.dvv[sender] + 1 {
            self.dvv[sender] = seq;
            while self.seen_ooo[sender].remove(&(self.dvv[sender] + 1)) {
                self.dvv[sender] += 1;
            }
        } else if seq > self.dvv[sender] {
            self.seen_ooo[sender].insert(seq);
        }
    }

    fn is_causally_ready(&self, msg: &BdrsmWireMsg<B>) -> bool {
        if msg.seq != self.dvv[msg.sender] + 1 {
            return false;
        }
        for (k, &dep_seq) in msg.deps.iter().enumerate() {
            if k == msg.sender {
                if dep_seq != msg.seq {
                    return false;
                }
            } else if dep_seq > self.dvv[k] {
                return false;
            }
        }
        true
    }

    /// Receive a remote brace-differential message. Returns number of messages newly applied.
    pub fn receive(&mut self, msg: BdrsmWireMsg<B>) -> usize {
        if self.is_duplicate(msg.sender, msg.seq) {
            self.duplicates_dropped += 1;
            return 0;
        }
        if !self.causal_delivery {
            self.state = self.state.add(&msg.delta);
            self.mark_seen(msg.sender, msg.seq);
            self.applied_ops += 1;
            return 1;
        }

        // Deduplicate against already-buffered messages as well
        if self.buf.iter().any(|m| m.sender == msg.sender && m.seq == msg.seq) {
            self.duplicates_dropped += 1;
            return 0;
        }

        self.buf.push(msg);
        let mut applied_now = 0;
        loop {
            let mut progressed = false;
            let mut idx = 0;
            while idx < self.buf.len() {
                if self.is_causally_ready(&self.buf[idx]) {
                    let ready = self.buf.swap_remove(idx);
                    self.state = self.state.add(&ready.delta);
                    self.mark_seen(ready.sender, ready.seq);
                    self.applied_ops += 1;
                    applied_now += 1;
                    progressed = true;
                } else {
                    idx += 1;
                }
            }
            if !progressed {
                break;
            }
        }
        applied_now
    }

    pub fn pending_buffer_len(&self) -> usize {
        self.buf.len()
    }

    pub fn seen_ooo_len(&self) -> usize {
        self.seen_ooo.iter().map(|s| s.len()).sum()
    }
}

/// Explicit Yang-Baxter Operational Transformation Oracle.
/// Does NOT use additive differentials; instead transforms raw `op` generated at causal context `P`
/// into `T(op, P^{-1} ∘ S)` and composes non-Abelianly via `S ∘ T(op, Δ)`.
/// Used to verify Theorem 2 equivalence against BDRSM.
#[derive(Clone, Debug)]
pub struct YangBaxterOtOracle<B: LeftBrace> {
    pub state: B,
    pub dvv: Vec<u64>,
    buf: Vec<OtTaggedOp<B>>,
}

#[derive(Clone, Debug)]
pub struct OtTaggedOp<B: LeftBrace> {
    pub sender: usize,
    pub seq: u64,
    pub deps: Vec<u64>,
    pub context_p: B,
    pub op: B,
}

impl<B: LeftBrace> YangBaxterOtOracle<B> {
    pub fn new(num_replicas: usize) -> Self {
        Self {
            state: B::zero(),
            dvv: vec![0; num_replicas],
            buf: Vec::new(),
        }
    }

    pub fn apply_or_buffer(&mut self, msg: OtTaggedOp<B>) {
        if msg.seq <= self.dvv[msg.sender] {
            return;
        }
        if self.buf.iter().any(|m| m.sender == msg.sender && m.seq == msg.seq) {
            return;
        }
        self.buf.push(msg);
        loop {
            let mut progressed = false;
            let mut idx = 0;
            while idx < self.buf.len() {
                let m = &self.buf[idx];
                let ready = m.seq == self.dvv[m.sender] + 1
                    && m.deps.iter().enumerate().all(|(k, &d)| {
                        if k == m.sender { d == m.seq } else { d <= self.dvv[k] }
                    });
                if ready {
                    let ready_msg = self.buf.swap_remove(idx);
                    let delta_conc = ready_msg.context_p.inv().compose(&self.state);
                    let transformed = B::ot_transform(&ready_msg.op, &delta_conc);
                    self.state = self.state.compose(&transformed);
                    self.dvv[ready_msg.sender] = ready_msg.seq;
                    progressed = true;
                } else {
                    idx += 1;
                }
            }
            if !progressed {
                break;
            }
        }
    }
}

// End of protocol module
