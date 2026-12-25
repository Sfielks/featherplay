//! CELT combinatorial PVQ pulse decoding (`cwrs.c`) for decode path.

use crate::entropy::EcDec;

// featherplay patch: the pulses go into the caller's buffer, and U(n, k) is read from a table,
// as in libopus. Upstream allocated two vectors and worked out a whole row anew for every
// vector of every band, and stepped it back for each of its dimensions. See VENDORED.md.

/// Most dimensions in one band.
pub(crate) const MAX_N: usize = 176;
/// Most of the smaller of `n` and `k + 1`: with more, V(n, k) doesn't fit 32 bits.
const MAX_LOW: usize = 14;

/// U(n, k) for the smaller and the larger of the two: it's symmetric. A sum that doesn't fit
/// wraps, as it does in `unext`.
static U: [[u32; MAX_N + 1]; MAX_LOW + 1] = {
    let mut u = [[0u32; MAX_N + 1]; MAX_LOW + 1];
    u[0][0] = 1;
    let mut n = 1;
    while n <= MAX_LOW {
        let mut k = 1;
        while k <= MAX_N {
            u[n][k] = u[n - 1][k].wrapping_add(u[n][k - 1]).wrapping_add(u[n - 1][k - 1]);
            k += 1;
        }
        n += 1;
    }
    u
};

#[inline]
fn u(n: usize, k: usize) -> u32 {
    U[n.min(k)][n.max(k)]
}

/// Compute U(n, k) row up to `k+1` and return V(n, k).
///
/// Params: `n` dimensions, `k` pulses.
/// Returns: `(u_row, v_nk)` where `u_row[i] = U(n, i)`.
fn ncwrs_urow(n: usize, k: usize) -> (Vec<u32>, u32) {
    let len = k + 2;
    let mut u = vec![0u32; len];
    u[0] = 0;
    u[1] = 1;
    for (idx, item) in u.iter_mut().enumerate().skip(2) {
        *item = ((idx as u32) << 1) - 1;
    }
    for _ in 2..n {
        unext(&mut u[1..], 1);
    }
    let v = u[k].wrapping_add(u[k + 1]);
    (u, v)
}

/// Advance one recurrence row for U-table generation.
///
/// Params: mutable row slice and first base value.
/// Returns: nothing.
fn unext(u: &mut [u32], mut u0: u32) {
    if u.len() < 2 {
        return;
    }
    for j in 1..u.len() {
        let u1 = u[j].wrapping_add(u[j - 1]).wrapping_add(u0);
        u[j - 1] = u0;
        u0 = u1;
    }
    let last = u.len() - 1;
    u[last] = u0;
}

/// Step recurrence backwards for one dimension removal.
///
/// Params: mutable row slice and first base value.
/// Returns: nothing.
fn uprev(u: &mut [u32], mut u0: u32) {
    if u.len() < 2 {
        return;
    }
    for j in 1..u.len() {
        let u1 = u[j].wrapping_sub(u[j - 1]).wrapping_sub(u0);
        u[j - 1] = u0;
        u0 = u1;
    }
    let last = u.len() - 1;
    u[last] = u0;
}

/// Decode CWRS index into signed pulse vector.
///
/// Params: `k` pulses, index `idx`, and mutable U-row scratch.
/// Returns: nothing; `y` holds the decoded vector.
fn cwrsi(mut k: usize, mut idx: u32, u: &mut [u32], y: &mut [i32]) {
    for yj in y.iter_mut() {
        let p = u[k + 1];
        let neg = idx >= p;
        if neg {
            idx = idx.wrapping_sub(p);
        }
        let yk = k;
        let mut cur = u[k];
        while cur > idx {
            k -= 1;
            cur = u[k];
        }
        idx = idx.wrapping_sub(cur);
        let val = (yk - k) as i32;
        *yj = if neg { -val } else { val };
        uprev(&mut u[..=k + 1], 0);
    }
}

/// The same, from the table.
fn cwrsi_table(mut k: usize, mut idx: u32, y: &mut [i32]) {
    let n = y.len();
    for (j, yj) in y.iter_mut().enumerate() {
        // The rest stays 0.
        if k == 0 {
            break;
        }
        let left = n - j;
        let p = u(left, k + 1);
        let neg = idx >= p;
        if neg {
            idx = idx.wrapping_sub(p);
        }
        let yk = k;
        let mut cur = u(left, k);
        while cur > idx {
            k -= 1;
            cur = u(left, k);
        }
        idx = idx.wrapping_sub(cur);
        let val = (yk - k) as i32;
        *yj = if neg { -val } else { val };
    }
}

/// Decode PVQ pulses from range coder.
///
/// Params: range decoder, `k` pulses and the vector they go into.
/// Returns: `(V(n, k), index)`; `y` holds the signed pulses.
pub(crate) fn decode_pulses(dec: &mut EcDec<'_>, k: usize, y: &mut [i32]) -> (u32, u32) {
    y.fill(0);
    let n = y.len();
    if n == 0 || k == 0 {
        return (0, 0);
    }
    if n >= 2 && n.max(k + 1) <= MAX_N && n.min(k + 1) <= MAX_LOW {
        let nc = u(n, k).wrapping_add(u(n, k + 1));
        let idx = dec.dec_uint(nc.max(2));
        cwrsi_table(k, idx, y);
        return (nc, idx);
    }
    let (mut row, nc) = ncwrs_urow(n, k);
    let idx = dec.dec_uint(nc.max(2));
    cwrsi(k, idx, &mut row, y);
    (nc, idx)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The table gives the pulses that the row did, for every vector it is used for.
    #[test]
    fn the_table_decodes_as_the_row() {
        for n in 2..=MAX_N {
            for k in 1..MAX_N {
                if n.min(k + 1) > MAX_LOW {
                    continue;
                }
                let (row, nc) = ncwrs_urow(n, k);
                assert_eq!(nc, u(n, k).wrapping_add(u(n, k + 1)), "V({n}, {k})");
                // What doesn't fit 32 bits is never asked for.
                let exact: u128 = {
                    let mut a = vec![1u128; k + 1];
                    for _ in 0..n {
                        let mut last = 1;
                        for i in 1..=k {
                            let now = a[i] + a[i - 1] + last;
                            last = std::mem::replace(&mut a[i], now);
                        }
                        a[0] = 1;
                    }
                    a[k]
                };
                if exact != u128::from(nc) {
                    continue;
                }
                for part in 0..=16u64 {
                    let idx = (u64::from(nc - 1) * part / 16) as u32;
                    let (mut a, mut b) = (vec![0; n], vec![0; n]);
                    cwrsi(k, idx, &mut row.clone(), &mut a);
                    cwrsi_table(k, idx, &mut b);
                    assert_eq!(a, b, "n {n}, k {k}, index {idx}");
                    let sum: i32 = b.iter().map(|v| v.abs()).sum();
                    assert_eq!(sum as usize, k);
                }
            }
        }
    }
}
