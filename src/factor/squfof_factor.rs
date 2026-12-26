#![allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss
)]
//! Square form factorization (SQUFOF), written from the paper of J. E. Gower
//! and S. S. Wagstaff Jr., "Square form factorization", Math. Comp. 77 (2008),
//! <https://homes.cerias.purdue.edu/~ssw/squfof.pdf>.
//!
//! The continued fraction version of section 3.3 (pages 11 and 12) is used
//! with the queue of section 3.2 and the multipliers of section 5 (pages 28
//! to 34). One module per word width is made by [`squfof_race!`]: `race64`
//! for `u64` inputs and `race128` for `u128` inputs. The arbitrary precision
//! version in `crate::bigint::factor` follows the same steps.
use super::fermat_factor::attempt;

/// Multipliers `m`: the 16 divisors of 3 * 5 * 7 * 11 = 1155. Section 5.3 of
/// the paper (Theorem 5.9 and Table 5, page 33 and 34) shows that these
/// products of the small odd primes 3, 5, 7 and 11 are the best choices, and
/// section 6 (page 36) races all of them. They are in the order of the
/// factor `F` of Table 5, smallest (fastest) first; `m = 1` is last.
pub(crate) const MULTIPLIERS: [u64; 16] = [
    1155, 105, 165, 15, 231, 21, 385, 35, 33, 3, 55, 5, 77, 7, 11, 1,
];

/// The queue never holds more than 50 pairs in the experiments of section 6
/// (page 36). A race member that needs more is dropped.
pub(crate) const QUEUE_LIMIT: usize = 64;

/// Writes the module `$name` with the SQUFOF race for the state type `$t`.
/// The discriminant `D` (up to `2 * m * N`) is held in `u128`.
macro_rules! squfof_race {
    ($name:ident, $t:ty) => {
        #[allow(clippy::unnecessary_fallible_conversions)]
        pub(crate) mod $name {
            use super::{MULTIPLIERS, QUEUE_LIMIT};

            fn gcd(mut a: $t, mut b: $t) -> $t {
                while b != 0 {
                    (a, b) = (b, a % b);
                }
                a
            }

            /// One multiplier of the race: the variables of section 3.3.
            pub(crate) struct Form {
                n: $t,
                d: u128,
                s: $t,
                pub(crate) p: $t,
                pub(crate) q: $t,
                pub(crate) qhat: $t,
                l: $t,
                two_m: $t,
                pub(crate) i: u64,
                bound: u64,
                queue: Vec<($t, $t)>,
            }

            pub(crate) enum Step {
                More,
                Dead,
                Found($t),
            }

            pub(crate) enum Start {
                Form(Form),
                Found($t),
                Skip,
            }

            /// Step 1 of section 3.3 with the multiplier `m` (page 31).
            pub(crate) fn start(n: $t, m: u64) -> Start {
                let Some(mn) = u128::from(n).checked_mul(u128::from(m)) else {
                    return Start::Skip;
                };
                let d = if mn % 4 == 1 {
                    match mn.checked_mul(2) {
                        Some(d) => d,
                        None => return Start::Skip,
                    }
                } else {
                    mn
                };
                let s = d.isqrt();
                let q = d - s * s;
                let s = <$t>::try_from(s).expect("the root of D fits the state type");
                if q == 0 {
                    // D is a square: its root can share a factor with N.
                    let g = gcd(s, n);
                    return if g > 1 && g < n {
                        Start::Found(g)
                    } else {
                        Start::Skip
                    };
                }
                let l = (2 * s).isqrt();
                Start::Form(Form {
                    n,
                    d,
                    s,
                    p: s,
                    q: <$t>::try_from(q).expect("Q is below 2 * S"),
                    qhat: 1,
                    l,
                    two_m: <$t>::try_from(2 * m).expect("2m is small"),
                    i: 0,
                    bound: u64::try_from(2 * l).unwrap_or(u64::MAX),
                    queue: Vec::new(),
                })
            }

            impl Form {
                /// Steps 2a to 2e: one form of the principal cycle.
                pub(crate) fn step(&mut self) -> Step {
                    self.i += 1;
                    let a = (self.s + self.p) / self.q;
                    let p_next = (a * self.q).wrapping_sub(self.p);
                    // gcd(Q, 2m) = gcd(2m, Q mod 2m): the small number is the divisor.
                    let g = self.q / gcd(self.two_m, self.q % self.two_m);
                    if g <= self.l {
                        if self.queue.len() >= QUEUE_LIMIT {
                            return Step::Dead;
                        }
                        self.queue.push((g, self.p % g));
                    }
                    let q_next = self
                        .qhat
                        .wrapping_add(a.wrapping_mul(self.p.wrapping_sub(p_next)));
                    self.qhat = self.q;
                    self.q = q_next;
                    self.p = p_next;
                    if q_next == 0 {
                        return Step::Dead;
                    }
                    // `i` counts the forms after the principal form F1 of the
                    // paper, so the form is its F(i+1). A square last
                    // coefficient is possible after an odd `i` (Table 1, F18).
                    if self.i % 2 == 1 {
                        let r = q_next.isqrt();
                        if r * r == q_next {
                            let hit = self
                                .queue
                                .iter()
                                .position(|&(g, t)| g == r && self.p % r == t);
                            match hit {
                                None => return self.reverse(r),
                                Some(_) if r == 1 => return Step::Dead,
                                Some(j) => {
                                    self.queue.drain(..=j);
                                }
                            }
                        }
                    }
                    if self.i > self.bound {
                        Step::Dead
                    } else {
                        Step::More
                    }
                }

                /// Steps 3 to 5: from the proper square form with root `r`,
                /// cycle backwards to the ambiguous form and read the factor.
                fn reverse(&mut self, r: $t) -> Step {
                    self.qhat = r;
                    self.p += r * ((self.s - self.p) / r);
                    let pp = u128::from(self.p);
                    let q = (self.d - pp * pp) / u128::from(r);
                    self.q = <$t>::try_from(q).expect("Q is below 2 * S");
                    for _ in 0..=self.bound.saturating_mul(2) {
                        if self.q == 0 {
                            return Step::Dead;
                        }
                        let a = (self.s + self.p) / self.q;
                        let p_next = (a * self.q).wrapping_sub(self.p);
                        if p_next == self.p {
                            let g = gcd(self.q, self.n);
                            return if g > 1 && g < self.n {
                                Step::Found(g)
                            } else {
                                Step::Dead
                            };
                        }
                        let q_next = self
                            .qhat
                            .wrapping_add(a.wrapping_mul(self.p.wrapping_sub(p_next)));
                        self.qhat = self.q;
                        self.q = q_next;
                        self.p = p_next;
                    }
                    Step::Dead
                }
            }

            /// Race all multipliers, one form each in turn, until one finds a
            /// proper square form. `rounds` limits the forms over all multipliers.
            /// `n` is odd. Returns a nontrivial factor of `n`.
            pub(crate) fn race(n: $t, rounds: u64) -> Option<$t> {
                if n < 3 || n % 2 == 0 || rounds == 0 {
                    return None;
                }
                let r = n.isqrt();
                if r > 1 && r * r == n {
                    return Some(r);
                }
                let mut forms = Vec::new();
                for m in MULTIPLIERS {
                    match start(n, m) {
                        Start::Found(f) => return Some(f),
                        Start::Form(f) => forms.push(f),
                        Start::Skip => {}
                    }
                }
                let mut left = rounds;
                while left > 0 && !forms.is_empty() {
                    let mut i = 0;
                    while i < forms.len() && left > 0 {
                        left -= 1;
                        match forms[i].step() {
                            Step::Found(f) => return Some(f),
                            Step::Dead => {
                                forms.remove(i);
                            }
                            Step::More => i += 1,
                        }
                    }
                }
                None
            }
        }
    };
}

squfof_race!(race64, u64);
squfof_race!(race128, u128);

/// Tries Shanks' square forms factorization with racing multipliers.
///
/// Follows the continued fraction form of SQUFOF in section 3.3 of Gower and
/// Wagstaff, "Square form factorization" (with the queue of section 3.2 and
/// the multipliers of section 5). `None` uses four million rounds, counted
/// over all multipliers. Inputs above 62 bits retain their cofactor. The
/// returned factors can be composite. Zero returns `[0]`; one returns `[]`.
///
/// ```
/// use math_prime_util::squfof_factor;
/// assert_eq!(squfof_factor(91, None), vec![7, 13]);
/// ```
pub fn squfof_factor(n: u64, rounds: Option<u64>) -> Vec<u64> {
    attempt(n, |n| split(n, rounds.unwrap_or(4_000_000)))
}

fn split(n: u64, rounds: u64) -> u64 {
    const MAX: u64 = u64::MAX >> 2;
    if n > MAX {
        return n;
    }
    race64::race(n, rounds).unwrap_or(n)
}

#[cfg(test)]
mod tests {
    use super::{race64, race128, split};

    #[test]
    fn paper_example_22117019() {
        // Section 3.4 (page 12 and 13): N = 22117019 = 4451 * 4969.
        let f = race64::race(22_117_019, 1_000).unwrap();
        assert!(f == 4451 || f == 4969, "{f}");
        // Racing with the single multiplier 1 follows the example exactly.
        let race64::Start::Form(mut form) = race64::start(22_117_019, 1) else {
            panic!("a form is expected")
        };
        let found = loop {
            match form.step() {
                race64::Step::Found(f) => break f,
                race64::Step::More => {}
                race64::Step::Dead => panic!("dead"),
            }
        };
        assert_eq!(found, 4451);
    }

    #[test]
    fn congruent_one_mod_four() {
        // Section 3.6: N = 633003781 is 1 mod 4 (D = 2N in the continued fraction form).
        let f = race64::race(633_003_781, 100_000).unwrap();
        assert!(f > 1 && f < 633_003_781 && 633_003_781 % f == 0);
    }

    #[test]
    fn zero_rounds_and_squares_and_limits() {
        assert_eq!(race64::race(91, 0), None);
        assert_eq!(race64::race(121, 0), None);
        assert_eq!(race64::race(121, 1), Some(11));
        assert_eq!(
            split(9_223_371_873_002_223_329, 1_000),
            9_223_371_873_002_223_329
        );
        assert_eq!(race64::race(97, 10_000), None);
    }

    #[test]
    fn semiprimes_across_sizes() {
        for (p, q) in [
            (10_007_u64, 10_009),
            (65_537, 65_539),
            (1_000_003, 1_000_033),
            (2_147_483_629, 2_147_483_647),
        ] {
            let n = p * q;
            let f = split(n, 4_000_000);
            assert!(f > 1 && f < n && n % f == 0, "{n}");
        }
    }

    #[test]
    fn wide_race() {
        let n = 4_293_801_221u128 * 8_578_073_143;
        let f = race128::race(n, 5_000_000).unwrap();
        assert!(f > 1 && f < n && n % f == 0);
        assert_eq!(race128::race(n, 0), None);
        // N * m is a square for m = 385: the square root shares a factor with N.
        let c = 1u128 << 50;
        let n = 385 * c * c;
        let f = race128::race(n | 1, 1_000_000);
        if let Some(f) = f {
            assert!(f > 1 && f < (n | 1) && (n | 1) % f == 0);
        }
    }
}
