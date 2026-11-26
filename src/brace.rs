//! Core Left Brace algebraic structures and concrete non-Abelian realizations.
//!
//! A Left Brace (A, +, ∘) equips a single set A with:
//!   - An Abelian group (A, +) with identity 0 and inverse -a
//!   - A (generally non-Abelian) group (A, ∘) with identity 0 and inverse a^{-1}
//!   - The left brace distributive law: a ∘ (b + c) = (a ∘ b) - a + (a ∘ c)
//!
//! From this single axiom follow:
//!   - λ_a(b) := -a + (a ∘ b) ∈ Aut(A, +)
//!   - λ : (A, ∘) -> Aut(A, +) is a group homomorphism: λ_{a ∘ b} = λ_a ∘ λ_b
//!   - Closed-form OT transform T(b, a) = λ_{a^{-1}}(b) = a^{-1} ∘ (a + b) satisfying TP1 & TP2
//!   - Set-theoretic Yang-Baxter solution r(x, y) = (λ_x(y), λ_x(y)^{-1} ∘ x ∘ y)
//!   - O(1) Brace-Differential collapse: δ_{op} = λ_P(op) = -P + (P ∘ op)

use std::fmt::Debug;

/// Deterministic SplitMix64 PRNG for zero-dependency reproducible experiments.
#[derive(Clone, Debug)]
pub struct Rng64 {
    state: u64,
}

impl Rng64 {
    pub fn new(seed: u64) -> Self {
        Self { state: seed }
    }

    #[inline]
    pub fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    #[inline]
    pub fn next_f64(&mut self) -> f64 {
        // Uniform in [-1.0, 1.0)
        let bits = (self.next_u64() >> 11) as f64 / ((1u64 << 53) as f64);
        bits * 2.0 - 1.0
    }

    #[inline]
    pub fn gen_range(&mut self, upper: usize) -> usize {
        (self.next_u64() % (upper as u64)) as usize
    }
}

/// Abstract Left Brace trait.
pub trait LeftBrace: Clone + Debug {
    /// Common identity element 0 for both (A, +) and (A, ∘).
    fn zero() -> Self;

    /// Abelian merge operation (A, +).
    fn add(&self, other: &Self) -> Self;

    /// Additive inverse -a in (A, +).
    fn neg(&self) -> Self;

    /// Additive subtraction a - b = a + (-b).
    fn sub(&self, other: &Self) -> Self {
        self.add(&other.neg())
    }

    /// Non-Abelian causal composition (A, ∘).
    fn compose(&self, other: &Self) -> Self;

    /// Group inverse a^{-1} in (A, ∘).
    fn inv(&self) -> Self;

    /// Brace automorphism λ_a(b) = -a + (a ∘ b).
    fn lambda(&self, b: &Self) -> Self {
        self.compose(b).sub(self)
    }

    /// Yang-Baxter Operational Transformation T(b, a) = λ_{a^{-1}}(b) = a^{-1} ∘ (a + b).
    fn ot_transform(b: &Self, a: &Self) -> Self {
        a.inv().compose(&a.add(b))
    }

    /// Canonical Rump set-theoretic Yang-Baxter R-matrix:
    /// r(x, y) = (λ_x(y), λ_x(y)^{-1} ∘ x ∘ y).
    fn yb_r_matrix(x: &Self, y: &Self) -> (Self, Self) {
        let u = x.lambda(y);
        let v = u.inv().compose(x).compose(y);
        (u, v)
    }

    /// O(1) Brace Differential for broadcasting local non-Abelian write `op` from context `state_p`.
    #[inline]
    fn brace_differential(state_p: &Self, op: &Self) -> Self {
        state_p.lambda(op)
    }

    /// Sample a random non-trivial element.
    fn random(rng: &mut Rng64) -> Self;
}

// ============================================================================
// Workload A: UT_16(Z / 2^64 Z) — Bit-Exact Discrete Non-Abelian Left Brace
// ============================================================================

pub const UT_N: usize = 16;
pub const UT_LEN: usize = UT_N * (UT_N - 1) / 2; // 120 strictly upper-triangular entries

/// Precomputed flat index for (r, c) with 0 <= r < c < 16.
#[inline(always)]
const fn ut_idx(r: usize, c: usize) -> usize {
    // Row r starts at offset: r*15 - r*(r-1)/2; column offset is (c - r - 1)
    r * UT_N - r * (r + 1) / 2 + (c - r - 1)
}

/// 16x16 strictly upper-triangular matrix over Z / 2^64 Z.
/// Represents the unitriangular matrix I + X with X^16 = 0.
/// Exact, zero floating-point drift, non-Abelian (nilpotency class 15).
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct UT16Mod64 {
    pub data: [u64; UT_LEN],
}

impl UT16Mod64 {
    /// Ring multiplication X * Y mod 2^64 inside the Jacobson radical N = UT_16(Z/2^64Z).
    #[inline]
    pub fn ring_mul(&self, other: &Self) -> Self {
        let mut out = [0u64; UT_LEN];
        for i in 0..UT_N {
            for k in (i + 1)..UT_N {
                let a_ik = self.data[ut_idx(i, k)];
                if a_ik == 0 {
                    continue;
                }
                for j in (k + 1)..UT_N {
                    let idx = ut_idx(i, j);
                    out[idx] = out[idx].wrapping_add(a_ik.wrapping_mul(other.data[ut_idx(k, j)]));
                }
            }
        }
        Self { data: out }
    }

    /// Commutator [A, B] = (A ∘ B) - (B ∘ A) = AB - BA in the radical ring.
    pub fn commutator(&self, other: &Self) -> Self {
        self.compose(other).sub(&other.compose(self))
    }

    pub fn is_zero(&self) -> bool {
        self.data.iter().all(|&x| x == 0)
    }

    /// Determinant of I + X is strictly 1 mod 2^64 because X is strictly upper-triangular.
    /// Returns true iff diagonal of I + X is all 1s and strictly lower triangle is all 0s (always true by construction).
    pub fn det_minus_one(&self) -> u64 {
        0
    }
}

impl LeftBrace for UT16Mod64 {
    fn zero() -> Self {
        Self { data: [0u64; UT_LEN] }
    }

    fn add(&self, other: &Self) -> Self {
        let mut out = [0u64; UT_LEN];
        for i in 0..UT_LEN {
            out[i] = self.data[i].wrapping_add(other.data[i]);
        }
        Self { data: out }
    }

    fn neg(&self) -> Self {
        let mut out = [0u64; UT_LEN];
        for i in 0..UT_LEN {
            out[i] = self.data[i].wrapping_neg();
        }
        Self { data: out }
    }

    /// X ∘ Y = X + Y + X*Y mod 2^64  (corresponds to (I + X)(I + Y) - I).
    fn compose(&self, other: &Self) -> Self {
        let prod = self.ring_mul(other);
        let mut out = [0u64; UT_LEN];
        for i in 0..UT_LEN {
            out[i] = self.data[i]
                .wrapping_add(other.data[i])
                .wrapping_add(prod.data[i]);
        }
        Self { data: out }
    }

    /// Exact group inverse in (A, ∘): (I + X)^{-1} - I = -X + X^2 - X^3 + ... - X^{15}.
    /// Terminates in at most 15 steps because X^{16} = 0 identically.
    fn inv(&self) -> Self {
        let mut acc = self.neg();
        let mut power = self.clone();
        for step in 2..UT_N {
            power = power.ring_mul(self);
            if power.is_zero() {
                break;
            }
            if step % 2 == 0 {
                acc = acc.add(&power);
            } else {
                acc = acc.sub(&power);
            }
        }
        acc
    }

    fn random(rng: &mut Rng64) -> Self {
        let mut data = [0u64; UT_LEN];
        for v in &mut data {
            *v = rng.next_u64();
        }
        Self { data }
    }
}

// ============================================================================
// Workload B: Truncated Non-Commutative Matrix Jets I + t*M_8(R)[t]/(t^4)
// ============================================================================

pub const JET_D: usize = 8;
pub const JET_K: usize = 4; // terms t^1, t^2, t^3 (degree < 4)
pub const JET_MAT_LEN: usize = JET_D * JET_D; // 64
pub const JET_TERMS: usize = JET_K - 1; // 3 dense 8x8 matrices

/// Dense 8x8 matrix helper over f64.
fn mat8_mul_f64(a: &[f64; JET_MAT_LEN], b: &[f64; JET_MAT_LEN]) -> [f64; JET_MAT_LEN] {
    let mut out = [0.0f64; JET_MAT_LEN];
    for i in 0..JET_D {
        for k in 0..JET_D {
            let aik = a[i * JET_D + k];
            for j in 0..JET_D {
                out[i * JET_D + j] += aik * b[k * JET_D + j];
            }
        }
    }
    out
}

/// Truncated matrix jet X = t*A_1 + t^2*A_2 + t^3*A_3 mod t^4 over f64.
/// Every element has X^4 = 0, forming a Jacobson radical ring (up to IEEE-754 rounding).
#[derive(Clone, Debug)]
pub struct MatrixJet8F64 {
    pub coeffs: [[f64; JET_MAT_LEN]; JET_TERMS],
}

impl MatrixJet8F64 {
    pub fn ring_mul(&self, other: &Self) -> Self {
        // (t A1 + t^2 A2 + t^3 A3)(t B1 + t^2 B2 + t^3 B3) mod t^4
        // t^1: 0
        // t^2: A1 B1
        // t^3: A1 B2 + A2 B1
        let mut coeffs = [[0.0f64; JET_MAT_LEN]; JET_TERMS];
        let a1b1 = mat8_mul_f64(&self.coeffs[0], &other.coeffs[0]);
        let a1b2 = mat8_mul_f64(&self.coeffs[0], &other.coeffs[1]);
        let a2b1 = mat8_mul_f64(&self.coeffs[1], &other.coeffs[0]);
        coeffs[1] = a1b1;
        for i in 0..JET_MAT_LEN {
            coeffs[2][i] = a1b2[i] + a2b1[i];
        }
        Self { coeffs }
    }

    pub fn max_abs_diff(&self, other: &Self) -> f64 {
        let mut m = 0.0f64;
        for t in 0..JET_TERMS {
            for i in 0..JET_MAT_LEN {
                let d = (self.coeffs[t][i] - other.coeffs[t][i]).abs();
                if d > m {
                    m = d;
                }
            }
        }
        m
    }

    #[allow(dead_code)]
    pub fn frobenius_norm(&self) -> f64 {
        let mut s = 0.0f64;
        for t in 0..JET_TERMS {
            for i in 0..JET_MAT_LEN {
                s += self.coeffs[t][i] * self.coeffs[t][i];
            }
        }
        s.sqrt()
    }
}

impl LeftBrace for MatrixJet8F64 {
    fn zero() -> Self {
        Self {
            coeffs: [[0.0f64; JET_MAT_LEN]; JET_TERMS],
        }
    }

    fn add(&self, other: &Self) -> Self {
        let mut coeffs = [[0.0f64; JET_MAT_LEN]; JET_TERMS];
        for t in 0..JET_TERMS {
            for i in 0..JET_MAT_LEN {
                coeffs[t][i] = self.coeffs[t][i] + other.coeffs[t][i];
            }
        }
        Self { coeffs }
    }

    fn neg(&self) -> Self {
        let mut coeffs = [[0.0f64; JET_MAT_LEN]; JET_TERMS];
        for t in 0..JET_TERMS {
            for i in 0..JET_MAT_LEN {
                coeffs[t][i] = -self.coeffs[t][i];
            }
        }
        Self { coeffs }
    }

    fn compose(&self, other: &Self) -> Self {
        let prod = self.ring_mul(other);
        let mut coeffs = [[0.0f64; JET_MAT_LEN]; JET_TERMS];
        for t in 0..JET_TERMS {
            for i in 0..JET_MAT_LEN {
                coeffs[t][i] = self.coeffs[t][i] + other.coeffs[t][i] + prod.coeffs[t][i];
            }
        }
        Self { coeffs }
    }

    fn inv(&self) -> Self {
        // -X + X^2 - X^3
        let x2 = self.ring_mul(self);
        let x3 = x2.ring_mul(self);
        self.neg().add(&x2).sub(&x3)
    }

    fn random(rng: &mut Rng64) -> Self {
        let mut coeffs = [[0.0f64; JET_MAT_LEN]; JET_TERMS];
        // Scale down slightly so higher powers don't overflow during 10^5 ops
        let scale = 0.02;
        for t in 0..JET_TERMS {
            for i in 0..JET_MAT_LEN {
                coeffs[t][i] = rng.next_f64() * scale;
            }
        }
        Self { coeffs }
    }
}

// ============================================================================
// Workload B-Exact: Matrix Jets over Z / 2^64 Z (Zero-Drift Non-Commuting Jets)
// ============================================================================

fn mat8_mul_u64(a: &[u64; JET_MAT_LEN], b: &[u64; JET_MAT_LEN]) -> [u64; JET_MAT_LEN] {
    let mut out = [0u64; JET_MAT_LEN];
    for i in 0..JET_D {
        for k in 0..JET_D {
            let aik = a[i * JET_D + k];
            if aik == 0 {
                continue;
            }
            for j in 0..JET_D {
                out[i * JET_D + j] = out[i * JET_D + j].wrapping_add(aik.wrapping_mul(b[k * JET_D + j]));
            }
        }
    }
    out
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct MatrixJet8Mod64 {
    pub coeffs: [[u64; JET_MAT_LEN]; JET_TERMS],
}

impl MatrixJet8Mod64 {
    pub fn ring_mul(&self, other: &Self) -> Self {
        let mut coeffs = [[0u64; JET_MAT_LEN]; JET_TERMS];
        let a1b1 = mat8_mul_u64(&self.coeffs[0], &other.coeffs[0]);
        let a1b2 = mat8_mul_u64(&self.coeffs[0], &other.coeffs[1]);
        let a2b1 = mat8_mul_u64(&self.coeffs[1], &other.coeffs[0]);
        coeffs[1] = a1b1;
        for i in 0..JET_MAT_LEN {
            coeffs[2][i] = a1b2[i].wrapping_add(a2b1[i]);
        }
        Self { coeffs }
    }
}

impl LeftBrace for MatrixJet8Mod64 {
    fn zero() -> Self {
        Self {
            coeffs: [[0u64; JET_MAT_LEN]; JET_TERMS],
        }
    }

    fn add(&self, other: &Self) -> Self {
        let mut coeffs = [[0u64; JET_MAT_LEN]; JET_TERMS];
        for t in 0..JET_TERMS {
            for i in 0..JET_MAT_LEN {
                coeffs[t][i] = self.coeffs[t][i].wrapping_add(other.coeffs[t][i]);
            }
        }
        Self { coeffs }
    }

    fn neg(&self) -> Self {
        let mut coeffs = [[0u64; JET_MAT_LEN]; JET_TERMS];
        for t in 0..JET_TERMS {
            for i in 0..JET_MAT_LEN {
                coeffs[t][i] = self.coeffs[t][i].wrapping_neg();
            }
        }
        Self { coeffs }
    }

    fn compose(&self, other: &Self) -> Self {
        let prod = self.ring_mul(other);
        let mut coeffs = [[0u64; JET_MAT_LEN]; JET_TERMS];
        for t in 0..JET_TERMS {
            for i in 0..JET_MAT_LEN {
                coeffs[t][i] = self.coeffs[t][i]
                    .wrapping_add(other.coeffs[t][i])
                    .wrapping_add(prod.coeffs[t][i]);
            }
        }
        Self { coeffs }
    }

    fn inv(&self) -> Self {
        let x2 = self.ring_mul(self);
        let x3 = x2.ring_mul(self);
        self.neg().add(&x2).sub(&x3)
    }

    fn random(rng: &mut Rng64) -> Self {
        let mut coeffs = [[0u64; JET_MAT_LEN]; JET_TERMS];
        for t in 0..JET_TERMS {
            for i in 0..JET_MAT_LEN {
                coeffs[t][i] = rng.next_u64();
            }
        }
        Self { coeffs }
    }
}

/// Verify all Left Brace, Yang-Baxter, TP1, TP2, and Differential Collapse axioms on random elements.
pub fn verify_algebraic_axioms<B: LeftBrace + PartialEq>(trials: usize, seed: u64) -> Result<(), String> {
    let mut rng = Rng64::new(seed);
    for t in 0..trials {
        let a = B::random(&mut rng);
        let b = B::random(&mut rng);
        let c = B::random(&mut rng);
        let p = B::random(&mut rng);
        let s = B::random(&mut rng);
        let op = B::random(&mut rng);

        // 1. Left brace axiom: a ∘ (b + c) == (a ∘ b) - a + (a ∘ c)
        let lhs = a.compose(&b.add(&c));
        let rhs = a.compose(&b).sub(&a).add(&a.compose(&c));
        if lhs != rhs {
            return Err(format!("Left brace axiom failed at trial {t}"));
        }

        // 2. Group inverse in (A, ∘): a ∘ a^{-1} == 0 and a^{-1} ∘ a == 0
        if a.compose(&a.inv()) != B::zero() || a.inv().compose(&a) != B::zero() {
            return Err(format!("Multiplicative inverse failed at trial {t}"));
        }

        // 3. TP1: a ∘ T(b, a) == b ∘ T(a, b) == a + b
        let t_ba = B::ot_transform(&b, &a);
        let t_ab = B::ot_transform(&a, &b);
        let s1 = a.compose(&t_ba);
        let s2 = b.compose(&t_ab);
        let sum = a.add(&b);
        if s1 != sum || s2 != sum {
            return Err(format!("TP1 failed at trial {t}"));
        }

        // 4. TP2: T(T(c, a), T(b, a)) == T(T(c, b), T(a, b))
        let tp2_lhs = B::ot_transform(&B::ot_transform(&c, &a), &t_ba);
        let tp2_rhs = B::ot_transform(&B::ot_transform(&c, &b), &t_ab);
        if tp2_lhs != tp2_rhs {
            return Err(format!("TP2 failed at trial {t}"));
        }

        // 5. Yang-Baxter Equation: r_12 r_23 r_12 (a,b,c) == r_23 r_12 r_23 (a,b,c)
        let (x1, y1) = B::yb_r_matrix(&a, &b);
        let (y2, z1) = B::yb_r_matrix(&y1, &c);
        let (x2, y3) = B::yb_r_matrix(&x1, &y2);

        let (ry1, rz1) = B::yb_r_matrix(&b, &c);
        let (rx1, ry2) = B::yb_r_matrix(&a, &ry1);
        let (ry3, rz2) = B::yb_r_matrix(&ry2, &rz1);
        if x2 != rx1 || y3 != ry3 || z1 != rz2 {
            return Err(format!("Yang-Baxter equation failed at trial {t}"));
        }

        // 6. Correspondence r(a, T(b, a)) == (b, T(a, b))
        let (yb_u, yb_v) = B::yb_r_matrix(&a, &t_ba);
        if yb_u != b || yb_v != t_ab {
            return Err(format!("YBE-OT correspondence failed at trial {t}"));
        }

        // 7. Theorem 2 Collapse: S ∘ T(op, P^{-1} ∘ S) == S + λ_P(op)
        let delta_conc = p.inv().compose(&s);
        let ot_applied = s.compose(&B::ot_transform(&op, &delta_conc));
        let brace_diff = B::brace_differential(&p, &op);
        let diff_applied = s.add(&brace_diff);
        if ot_applied != diff_applied {
            return Err(format!("Theorem 2 collapse failed at trial {t}"));
        }
    }
    Ok(())
}
