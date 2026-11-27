mod baselines;
mod brace;
mod net_demo;
mod protocol;
mod simulator;

use std::time::Instant;

fn main() {
    println!("==================================================================");
    println!("  BDRSM: Left-Brace OT Collapse Benchmark");
    println!("  Causal Non-Abelian Composition + Abelian Additive Merge");
    println!("==================================================================\n");

    let t0 = Instant::now();
    print!("[1/4] Verifying Left Brace, TP1, TP2, Yang-Baxter & Collapse axioms... ");
    match simulator::run_axiom_suite() {
        Ok(()) => println!("PASS (2,000 algebraic trials across UT16Mod64 & MatrixJet8Mod64)"),
        Err(e) => {
            eprintln!("FAIL: {e}");
            std::process::exit(1);
        }
    }

    println!("[2/4] Running 100,000 adversarial causal DAGs across 64 replicas + partition stress...");
    let report = simulator::run_adversarial_dags(100_000, 64);

    println!(
        "  - Bit-Exact Convergence (Causal BDRSM, 64 replicas): {}/{} ({:.3}%)",
        report.bdrsm_bit_exact_matches,
        report.dag_count,
        100.0 * report.bdrsm_bit_exact_matches as f64 / report.dag_count as f64
    );
    println!(
        "  - Exact Match vs Explicit Yang-Baxter OT Oracle:     {}/{} ({:.3}%)",
        report.ot_oracle_exact_matches,
        report.dag_count,
        100.0 * report.ot_oracle_exact_matches as f64 / report.dag_count as f64
    );
    println!(
        "  - Out-of-Order Immediate Mutual SEC (64 replicas):  {}/{} ({:.3}%)",
        report.immediate_mutual_sec_matches,
        report.dag_count,
        100.0 * report.immediate_mutual_sec_matches as f64 / report.dag_count as f64
    );
    println!(
        "  - Immediate vs Causal-OT Equivalence (gap-free DAGs): {}/{} ({:.3}%)",
        report.immediate_causal_equiv_matches,
        report.dag_count,
        100.0 * report.immediate_causal_equiv_matches as f64 / report.dag_count as f64
    );
    println!(
        "  - Group-Manifold Violations det(I+S)!=1 (BDRSM):     {}",
        report.bdrsm_manifold_violations
    );
    println!(
        "  - Non-Abelian Commutators Verified ([A,B] != 0):     {}/{}",
        report.causal_nonabelian_verified, report.dag_count
    );
    println!(
        "  - Naive GL_16 Additive Delta Manifold Violations:    {}/{} ({:.1}% corrupted)",
        report.naive_delta_violations,
        report.naive_delta_trials,
        100.0 * report.naive_delta_violations as f64 / report.naive_delta_trials as f64
    );
    println!(
        "  - Heuristic Pairwise OT Divergences (3 writers):     {}/{} ({:.1}% failed TP2)",
        report.heuristic_ot_divergences,
        report.heuristic_ot_trials,
        100.0 * report.heuristic_ot_divergences as f64 / report.heuristic_ot_trials as f64
    );
    println!(
        "  - Workload B (MatrixJet8F64, 10^5 ops) Float Drift:  {:.3e} (threshold 1e-11)",
        report.jet_f64_max_drift
    );
    println!(
        "  - Workload B-Exact (MatrixJet8Mod64, 10^5 ops):      {}",
        if report.jet_mod64_exact_match {
            "BIT-EXACT MATCH (0 drift)"
        } else {
            "DIVERGED"
        }
    );
    println!(
        "  - Latency: BDRSM p99 write = {:.2} us, p99 merge = {:.2} us | Raft WAN p99 = {:.1} ms",
        report.bdrsm_p99_write_us, report.bdrsm_p99_merge_us, report.raft_p99_write_ms
    );
    println!(
        "  - Minority-Partition Availability: BDRSM = {:.1}% | Raft = {:.1}%",
        report.bdrsm_minority_avail_pct, report.raft_minority_avail_pct
    );

    println!("\n[3/4] Running History-Size Scaling Benchmark (|H| = 100 -> 1,000,000)...");
    let scaling = simulator::run_history_scaling_benchmark();
    for (h, b_us, d_us) in &scaling {
        if d_us.is_nan() {
            println!("  |H| = {:>9}: BDRSM merge = {:>6.2} us | DAG Replay = (skipped >5k, O(|H|))", h, b_us);
        } else {
            println!("  |H| = {:>9}: BDRSM merge = {:>6.2} us | DAG Replay = {:>9.2} us", h, b_us, d_us);
        }
    }

    println!("\n[4/4] Running Live Asynchronous TCP Socket Cluster (8 replicas, 80 concurrent ops + quiescent leaf undo)...");
    match net_demo::run_tcp_cluster_demo() {
        Ok(total_ops) => println!("  PASS: All 8 live TCP nodes converged bit-identically across {total_ops} ops + quiescent leaf undo."),
        Err(e) => {
            eprintln!("  FAIL: {e}");
            std::process::exit(1);
        }
    }

    println!("\nTotal elapsed time: {:.2}s", t0.elapsed().as_secs_f64());
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::brace::{LeftBrace, MatrixJet8Mod64, Rng64, UT16Mod64};
    use crate::protocol::BdrsmReplica;

    #[test]
    fn algebraic_axioms_hold() {
        simulator::run_axiom_suite().unwrap();
    }

    #[test]
    fn non_abelian_causal_order_preserved_under_concurrency() {
        let mut rng = Rng64::new(42);
        let a = UT16Mod64::random(&mut rng);
        let x = UT16Mod64::random(&mut rng);
        let b = UT16Mod64::random(&mut rng);

        assert_ne!(a.compose(&x), x.compose(&a), "Must be non-Abelian");

        let mut r1 = BdrsmReplica::new(0, 2, true);
        let mut r2 = BdrsmReplica::new(1, 2, true);

        let ma = r1.local_write(&a);
        let mx = r1.local_write(&x);
        let mb = r2.local_write(&b);

        r1.receive(mb);
        r2.receive(ma);
        r2.receive(mx);

        assert_eq!(r1.state, r2.state);
        assert_eq!(r1.state, a.compose(&x).add(&b));
        assert_ne!(r1.state, x.compose(&a).add(&b));
    }

    #[test]
    fn leaf_only_distributed_undo() {
        let mut rng = Rng64::new(99);
        let a = MatrixJet8Mod64::random(&mut rng);
        let b = MatrixJet8Mod64::random(&mut rng);

        let mut r1 = BdrsmReplica::new(0, 2, true);
        let mut r2 = BdrsmReplica::new(1, 2, true);

        let ma = r1.local_write(&a);
        let mb = r2.local_write(&b);
        let undo_a = r1.local_undo(&ma.delta);

        r2.receive(ma);
        r2.receive(undo_a);
        r1.receive(mb);

        assert_eq!(r1.state, r2.state);
        assert_eq!(r1.state, b);
    }

    #[test]
    fn causal_successor_undo_leaves_lambda_twist() {
        // Demonstrates the exact scope limit of additive undo:
        // If `x` causally depends on `a`, subtracting `delta_a` leaves λ_a(x) != x.
        let mut rng = Rng64::new(123);
        let a = UT16Mod64::random(&mut rng);
        let x = UT16Mod64::random(&mut rng);

        let mut r = BdrsmReplica::new(0, 1, true);
        let ma = r.local_write(&a);
        let _mx = r.local_write(&x);
        let _undo = r.local_undo(&ma.delta);

        assert_eq!(r.state, a.lambda(&x));
        assert_ne!(r.state, x);
    }

    #[test]
    fn live_tcp_cluster_converges() {
        assert_eq!(net_demo::run_tcp_cluster_demo().unwrap(), 81);
    }
}
