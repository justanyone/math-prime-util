//! Integer complexity: the least number of ones in an expression of `n` that
//! uses `+` and `*` (and brackets).
//!
//! Written from equation (1) of the paper on integer complexity at
//! <https://arxiv.org/pdf/1404.2183>, section 1: `||1|| = 1` and for `n > 1`
//! `||n|| = min(||a|| + ||b||)` over `a, b < n` with `a + b = n` or `a * b = n`.
//!
//! The table is built for all values up to a limit, upward, by this
//! module's own search order (proofs below), and then cached.
//!
//! * `||n|| <= ||n - 1|| + 1` (the split `1 + (n - 1)`) starts the search.
//! * Products: when `||i||` is final, every `i * j` with `2 <= j <= i` gets
//!   the candidate `||i|| + ||j||`. A factor pair `d * e = n` with `d >= e`
//!   has `d < n`, so when `n` is reached all its products have been seen.
//! * Sums: let `(a, b)` be an optimal split with `||a|| <= ||b||`. Then
//!   `2 ||a|| <= ||n||`, so `a` is found among the numbers with complexity
//!   at most half of the best value known, and the search needs only those
//!   `a`. They are kept in one list per complexity value.
//! * Window: let `up_to[v]` be the largest `m < n` with `||m|| <= v`. If
//!   `||a|| = v`, `a + b = n` and `||a|| + ||b|| < best` then `||b|| <=
//!   best - 1 - v`, so `b <= up_to[best - 1 - v]`, and `a <= up_to[v]`. Only
//!   the entries of the list of `v` between `n - up_to[best - 1 - v]` and
//!   `up_to[v]` can improve `best`. The lists are in ascending order.
//! * Bound for the lists: `||2m|| <= ||m|| + 2` (`2` is `1 + 1`) and
//!   `||2m + 1|| <= ||m|| + 3`, so by induction `||n|| <= 1 + 3 * floor(log2 n)`.
//!   Hence only values `v <= (1 + 3 * floor(log2 limit)) / 2` are needed.
#![allow(clippy::cast_possible_truncation)] // Values are below 128; entries below 2^32.
use std::sync::Mutex;

static CACHE: Mutex<Vec<u8>> = Mutex::new(Vec::new());

/// Returns the least number of ones needed to express `n` with `+` and `*`.
///
/// Zero returns `None` and clears the cache. Follows equation (1) of
/// <https://arxiv.org/pdf/1404.2183>; the table of values is cached and grows
/// by doubling.
///
/// # Panics
///
/// Panics if `n` exceeds `i64::MAX`, or the table would need more than
/// `u32::MAX` entries, or its size exceeds the address space.
///
/// ```
/// assert_eq!(math_prime_util::integer_complexity(12), Some(7));
/// ```
pub fn integer_complexity(n: u64) -> Option<u64> {
    assert!(
        i64::try_from(n).is_ok(),
        "integer_complexity: input too large"
    );
    let index = usize::try_from(n).expect("integer_complexity: input too large");
    // Recovering the guard also permits a reset after an allocation panic.
    let mut cache = CACHE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if n == 0 {
        *cache = Vec::new();
        return None;
    }
    if index >= cache.len() {
        let want = index.max(2 * cache.len().saturating_sub(1)).max(1 << 15);
        *cache = table(want);
    }
    Some(u64::from(cache[index]))
}

/// Largest complexity of any `n` the table can hold (see the bound above:
/// `1 + 3 * 31 = 94` for `n < 2^32`).
const MAX_VALUE: usize = 127;

/// The table of `||n||` for `0 <= n <= limit` (index 0 holds 0).
fn table(limit: usize) -> Vec<u8> {
    assert!(
        u32::try_from(limit).is_ok_and(|l| l < u32::MAX),
        "integer_complexity: input too large"
    );
    let top = (3 * limit.ilog2() as usize).div_ceil(2);
    let mut c = vec![u8::MAX; limit.checked_add(1).expect("capacity overflow")];
    let mut by_value: Vec<Vec<u32>> = vec![Vec::new(); top + 1];
    // up_to[v]: the largest m below the current n with ||m|| <= v (0: none).
    let mut up_to = [0_usize; MAX_VALUE + 1];
    // Largest value seen; `up_to[v]` for larger `v` equals `up_to[seen]`.
    let mut seen = 1;
    c[0] = 0;
    for n in 1..=limit {
        if n == 1 {
            c[1] = 1;
        } else {
            // c[n] holds the best product so far (u8::MAX if none).
            let mut best = c[n].min(c[n - 1] + 1);
            let mut v = 1;
            while v <= top && 2 * v < usize::from(best) {
                // A split (a, n - a) with ||a|| = v that beats `best` has
                // ||n - a|| <= best - 1 - v, so n - a <= up_to[best - 1 - v]
                // and a <= up_to[v]; only that window of the list is read.
                let w = usize::from(best) - 1 - v;
                let hi = up_to[v];
                let lo = n.saturating_sub(up_to[w.min(seen)]);
                if lo <= hi {
                    let list = &by_value[v];
                    let from = list.partition_point(|&a| (a as usize) < lo);
                    for &a in &list[from..] {
                        if a as usize > hi {
                            break;
                        }
                        best = best.min(v as u8 + c[n - a as usize]);
                    }
                }
                v += 1;
            }
            c[n] = best;
        }
        let value = usize::from(c[n]);
        if value <= top {
            by_value[value].push(n as u32);
        }
        if value > seen {
            // Values between the old and the new maximum had no new member.
            for v in seen + 1..value {
                up_to[v] = up_to[seen];
            }
            seen = value;
        }
        for slot in &mut up_to[value..=seen] {
            *slot = n;
        }
        let mut j = 2;
        while j <= n && n * j <= limit {
            c[n * j] = c[n * j].min(c[n] + c[j]);
            j += 1;
        }
    }
    c
}

#[cfg(test)]
mod tests {
    use super::{integer_complexity, table};

    /// Complexity by the textbook recurrence: sums and products of smaller values.
    fn reference(limit: usize) -> Vec<u8> {
        let mut c = vec![0_u8; limit + 1];
        for n in 1..=limit {
            let mut best = if n == 1 { 1 } else { u8::MAX };
            for a in 1..=n / 2 {
                best = best.min(c[a] + c[n - a]);
            }
            let mut d = 2;
            while d * d <= n {
                if n % d == 0 {
                    best = best.min(c[d] + c[n / d]);
                }
                d += 1;
            }
            c[n] = best;
        }
        c
    }

    #[test]
    fn known_values() {
        let c = table(100);
        assert_eq!(c[1], 1);
        assert_eq!(c[12], 7);
        assert_eq!(c[27], 9);
        assert_eq!(c[11], 8);
    }

    #[test]
    fn matches_the_recurrence() {
        let want = reference(6_000);
        let got = table(6_000);
        assert_eq!(got[1..=6_000], want[1..=6_000]);
        for n in [1_u64, 2, 3, 11, 12, 27, 239, 1_000, 5_999] {
            assert_eq!(
                integer_complexity(n),
                Some(u64::from(want[usize::try_from(n).unwrap()]))
            );
        }
    }

    #[test]
    fn a_larger_table_equals_the_recurrence() {
        let want = reference(40_000);
        let got = table(40_000);
        assert_eq!(got[1..], want[1..]);
    }

    #[test]
    fn growth_keeps_the_values() {
        // 2^16 = 2 * 2^15 and the table after a doubling agrees with a direct one.
        assert_eq!(integer_complexity(32_768), Some(30));
        assert_eq!(integer_complexity(65_536), Some(32));
        assert_eq!(table(32_768)[..], table(65_536)[..=32_768]);
    }

    #[test]
    fn repeated_calls_and_concurrent_resets() {
        let threads: Vec<_> = (0..4)
            .map(|_| {
                std::thread::spawn(|| {
                    assert_eq!(integer_complexity(0), None);
                    for _ in 0..2 {
                        assert_eq!(integer_complexity(12), Some(7));
                        assert_eq!(integer_complexity(27), Some(9));
                    }
                })
            })
            .collect();
        for thread in threads {
            thread.join().unwrap();
        }
    }

    #[test]
    #[should_panic(expected = "input too large")]
    fn invalid_input() {
        integer_complexity(u64::MAX);
    }
}
