//! 順方向の DCT (IJG の jfdctint.c の整数の計算) と量子化。

use sake_num::{Absent, Clamped, OrAbsent as _};

use super::tables::Quantizer;

/// 量子化した係数 (行の順)。
pub(super) type Block = [i16; 64];

/// 固定小数点 13 ビットの係数を掛ける。
const fn times(value: i32, factor: i32) -> i32 {
    value.wrapping_mul(factor)
}

/// 下の `bits` ビットを四捨五入して落とす。
const fn descale(value: i32, bits: u32) -> i32 {
    value.wrapping_add(1 << bits.wrapping_sub(1)) >> bits
}

/// 一次元の 8 点の DCT。`scale` は偶数番の 0 と 4 の値の扱い、`bits` はその他の落とすビット数。
fn pass([a0, a1, a2, a3, a4, a5, a6, a7]: [i32; 8], even: impl Fn(i32) -> i32, bits: u32) -> [i32; 8] {
    let (s0, d0) = (a0.wrapping_add(a7), a0.wrapping_sub(a7));
    let (s1, d1) = (a1.wrapping_add(a6), a1.wrapping_sub(a6));
    let (s2, d2) = (a2.wrapping_add(a5), a2.wrapping_sub(a5));
    let (s3, d3) = (a3.wrapping_add(a4), a3.wrapping_sub(a4));
    let (t10, t13) = (s0.wrapping_add(s3), s0.wrapping_sub(s3));
    let (t11, t12) = (s1.wrapping_add(s2), s1.wrapping_sub(s2));
    let z1 = times(t12.wrapping_add(t13), 4433);
    let o2 = descale(z1.wrapping_add(times(t13, 6270)), bits);
    let o6 = descale(z1.wrapping_add(times(t12, -15137)), bits);
    let z5 = times(d3.wrapping_add(d1).wrapping_add(d2.wrapping_add(d0)), 9633);
    let z1 = times(d3.wrapping_add(d0), -7373);
    let z2 = times(d2.wrapping_add(d1), -20995);
    let z3 = times(d3.wrapping_add(d1), -16069).wrapping_add(z5);
    let z4 = times(d2.wrapping_add(d0), -3196).wrapping_add(z5);
    let o7 = descale(times(d3, 2446).wrapping_add(z1).wrapping_add(z3), bits);
    let o5 = descale(times(d2, 16819).wrapping_add(z2).wrapping_add(z4), bits);
    let o3 = descale(times(d1, 25172).wrapping_add(z2).wrapping_add(z3), bits);
    let o1 = descale(times(d0, 12299).wrapping_add(z1).wrapping_add(z4), bits);
    [even(t10.wrapping_add(t11)), o1, o2, o3, even(t10.wrapping_sub(t11)), o5, o6, o7]
}

/// 8x8 の画素の DCT。値は正規の DCT の 8 倍。
pub(super) fn transform(samples: &[u8; 64]) -> [i32; 64] {
    let mut data = [0_i32; 64];
    for (out, line) in data.as_chunks_mut::<8>().0.iter_mut().zip(samples.as_chunks::<8>().0) {
        *out = pass(line.map(|sample| i32::from(sample).wrapping_sub(128)), |value| value << 2, 11);
    }
    let mut out = [0_i32; 64];
    let (rows, _) = data.as_chunks::<8>();
    for column in 0..8 {
        let mut taken = [0; 8];
        for (to, row) in taken.iter_mut().zip(rows) {
            if let Some(&from) = row.get(column) {
                *to = from;
            }
        }
        let done = pass(taken, |value| descale(value, 2), 15);
        for (value, row) in done.into_iter().zip(out.as_chunks_mut::<8>().0) {
            if let Some(cell) = row.get_mut(column) {
                *cell = value;
            }
        }
    }
    out
}

/// DCT して、表の値の 8 倍で割る (半分は 0 から遠い方へ丸める)。
pub(super) fn forward(samples: &[u8; 64], quantizer: Quantizer) -> Block {
    let mut block = [0; 64];
    for ((out, value), step) in block.iter_mut().zip(transform(samples)).zip(quantizer.steps()) {
        let divisor = u32::from(step) << 3;
        // 表の値は 1 以上なので、割る数は 0 にならない。
        let magnitude = i16::clamped(value.unsigned_abs().saturating_add(divisor >> 1).checked_div(divisor).absent(Absent::Unset, 0));
        *out = if value < 0 { magnitude.saturating_neg() } else { magnitude };
    }
    block
}
