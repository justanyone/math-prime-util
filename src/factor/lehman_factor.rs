#![allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss
)]
//! Lehman's factorization method, written from Theorem 2.1 of Markus
//! Hittmeir, "A Generalization of Lehman's Factoring Algorithm" and its
//! preliminaries, <https://arxiv.org/pdf/2006.16729>.
use super::fermat_factor::attempt_list;
use crate::{gcd, is_prime};

/// Largest input for the search. Then `4 * k * n` stays below `2^62`.
const CUTOFF: u64 = 8_796_393_022_207;

/// Trial division limit for an input above [`CUTOFF`]. Primes up to this
/// limit are removed there; the search itself does not run.
pub(crate) const BIG_TRIAL_LIMIT: u64 = 1009;

/// Tries Lehman's factorization method.
///
/// Follows Theorem 2.1 of Hittmeir, "A Generalization of Lehman's Factoring
/// Algorithm" (arXiv 2006.16729). For `n = p q` with `p` between
/// `(n / (eta + 1))^(1/2)` and `n^(1/2)`, some `k <= eta` and `x` with
/// `0 <= x - sqrt(4 k n) <= n^(1/2) / (4 k^(1/2) (eta + 1))` make `x^2 - 4 k n`
/// a square `y^2`. Then `gcd(x + y, n)` is a proper factor. The search uses
/// `eta` of about the cube root of `n`. Trial division defaults to true: it
/// removes the primes up to the cube root of `n`, so what remains has at
/// most two prime factors and the theorem applies. The search stops at
/// 8,796,393,022,207; above that only trial division by the primes up to
/// 1009 runs (when true). A failed attempt retains the cofactor. Factors can
/// be composite. Zero returns `[0]`; one returns `[]`.
///
/// ```
/// use math_prime_util::lehman_factor;
/// assert_eq!(lehman_factor(91, None), vec![7, 13]);
/// ```
pub fn lehman_factor(n: u64, do_trial: Option<bool>) -> Vec<u64> {
    attempt_list(n, |n| split(n, do_trial.unwrap_or(true)))
}

/// Trial division of `m` by the odd numbers from 7 to `limit`, every power.
/// A composite divisor never occurs: its prime factors are gone by then.
fn strip_small(m: &mut u64, limit: u64, out: &mut Vec<u64>) {
    let mut p = 7;
    while p <= limit && p * p <= *m {
        while *m % p == 0 {
            out.push(p);
            *m /= p;
        }
        p += 2;
    }
}

/// Floor of the square root: a float estimate, then corrected up or down.
fn isqrt(n: u64) -> u64 {
    let mut r = (n as f64).sqrt() as u64;
    while r * r > n {
        r -= 1;
    }
    while (r + 1) * (r + 1) <= n {
        r += 1;
    }
    r
}

fn icbrt(n: u64) -> u64 {
    let mut r = (n as f64).cbrt() as u64;
    while r * r * r > n {
        r -= 1;
    }
    while (r + 1) * (r + 1) * (r + 1) <= n {
        r += 1;
    }
    r
}

/// The search of Theorem 2.1 on an odd `m` below the cutoff: a proper factor.
pub(crate) fn search(m: u64) -> Option<u64> {
    let root = m.isqrt();
    let eta = icbrt(m) + 1;
    for k in 1..=eta {
        let target = 4 * k * m;
        let mut x = isqrt(target);
        if x * x < target {
            x += 1;
        }
        // The width of the interval of the theorem, rounded up.
        let width = (root + 1) / (4 * k.isqrt() * (eta + 1));
        for x in x..=x + width {
            let diff = x * x - target;
            let y = isqrt(diff);
            if y * y == diff {
                for g in [gcd(x + y, m), gcd(x - y, m)] {
                    if g > 1 && g < m {
                        return Some(g);
                    }
                }
            }
        }
    }
    None
}

fn split(n: u64, do_trial: bool) -> Vec<u64> {
    let mut out = Vec::new();
    let mut m = n;
    if do_trial {
        strip_small(
            &mut m,
            if n > CUTOFF {
                BIG_TRIAL_LIMIT
            } else {
                icbrt(n)
            },
            &mut out,
        );
        if m == 1 {
            return out;
        }
        if is_prime(m) != 0 {
            out.push(m);
            return out;
        }
    }
    if m > CUTOFF {
        out.push(m);
        return out;
    }
    let r = m.isqrt();
    if r * r == m {
        out.extend([r, r]);
        return out;
    }
    match search(m) {
        Some(g) => {
            let (a, b) = (g.min(m / g), g.max(m / g));
            out.extend([a, b]);
        }
        None => out.push(m),
    }
    out.sort_unstable();
    out
}

#[cfg(test)]
mod tests {
    use super::{search, split};

    #[test]
    fn odd_multiplier_and_square_paths() {
        // k = 1 is odd. The search must use the odd residue class.
        assert_eq!(split(15_707, false), [113, 139]);
        // An exact square returns its root twice.
        assert_eq!(split(127 * 127, false), [127, 127]);
    }

    #[test]
    fn trial_fallback_keeps_multiplicity() {
        assert_eq!(split(89_u64.pow(3), true), vec![89, 89, 89]);
        assert_eq!(split(1009, true), vec![1009]);
        assert_eq!(split(1009, false), vec![1009]);
    }

    #[test]
    fn search_finds_a_proper_factor_of_balanced_and_skewed_products() {
        // Theorem 2.1: every product of two primes above the cube root splits.
        for (p, q) in [
            (101_u64, 103),
            (1009, 1013),
            (10_007, 99_991),
            (1_000_003, 2_999_999),
            (65_537, 131_071),
        ] {
            let n = p * q;
            if n < super::CUTOFF {
                let g = search(n).unwrap_or_else(|| panic!("{n}"));
                assert!(g == p || g == q, "{n} {g}");
            }
        }
    }

    #[test]
    fn products_are_exact_across_sizes_and_trial() {
        use crate::factor::test_support::wide_inputs;
        for n in wide_inputs() {
            for do_trial in [true, false] {
                let got = split(n, do_trial);
                assert_eq!(got.iter().product::<u64>(), n, "split({n},{do_trial})");
            }
        }
    }
}
