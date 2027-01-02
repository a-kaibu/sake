//! 一つの並びのぼかし。縮め、余白を足して畳み込み、直線で広げる。
//!
//! 余白は重みの数を 4 の倍数に切り上げた長さ。並びがそれより長ければ端を含めずに折り返し、短ければ端の値を繰り返す。広げる指定では 0。

use sake_num::{Absent, OrAbsent as _};

use super::kernel::Kernel;

/// 畳み込みの結果の丸め。
const HALF: u32 = 128;
/// 直線で広げる値の上限 (255 の 7 ビットの固定小数)。
const TOP: i32 = 0x7F80;

/// 255 以下に切った値。
fn low_byte(value: u32) -> u8 {
    let [byte, ..] = value.min(u32::from(u8::MAX)).to_le_bytes();
    byte
}

/// 余白を含む並び `from` の、端を越えた位置の値。
fn sample(from: &[u8], index: isize, (pad, edge): (usize, bool)) -> u8 {
    if let Some(&value) = usize::try_from(index).ok().and_then(|at| from.get(at)) {
        return value;
    }
    if edge {
        return 0;
    }
    let last = from.len().saturating_sub(1).cast_signed();
    let folded = if from.len() > pad {
        if index < 0 { index.saturating_neg() } else { last.saturating_mul(2).saturating_sub(index) }
    } else {
        index
    };
    from.get(folded.clamp(0, last).unsigned_abs()).copied().absent(Absent::PastEnd, 0)
}

/// 並び `values` を `kernel` で畳み込んだ値と、余白の初めの値。
fn convolve(values: &[u8], kernel: &Kernel, edge: bool) -> (Vec<u8>, u8) {
    let pad = (kernel.half().saturating_add(4) / 4).saturating_mul(4).saturating_sub(1);
    let out = (0..values.len().cast_signed())
        .map(|x| {
            let mut sum = HALF;
            for (away, row) in (0_isize..).zip(&kernel.table) {
                for at in [x.saturating_sub(away), x.saturating_add(away)] {
                    sum = sum.saturating_add(row.get(usize::from(sample(values, at, (pad, edge)))).copied().absent(Absent::PastEnd, 0));
                }
            }
            low_byte(sum >> 8)
        })
        .collect();
    (out, sample(values, pad.cast_signed().saturating_neg(), (pad, edge)))
}

/// 16 ビットの固定小数の足し算。負へ回れば、下がるなら 0、上がるなら 255。
const fn clamped(value: i32, step: i32) -> i32 {
    let sum = wrapped(value.wrapping_add(step));
    if sum >= 0 {
        sum
    } else if step < 0 {
        0
    } else {
        TOP
    }
}

/// 下の 16 ビットを符号付きで読む。
const fn wrapped(value: i32) -> i32 {
    let [low, high, ..] = value.to_le_bytes();
    let [_, sign] = i16::from_le_bytes([low, high]).to_le_bytes();
    let fill = if sign & 0x80 == 0 { 0 } else { 0xFF };
    i32::from_le_bytes([low, high, fill, fill])
}

/// 7 ビットの固定小数の整数の部分の下 1 バイト。
const fn whole_part(value: i32) -> u8 {
    let [byte, ..] = ((value & 0xFFFF) >> 7).to_le_bytes();
    byte
}

/// 縮めた並び `small` を、元の長さ `out` へ直線で広げる。`shift` は縮めた段数。`next` は `small` の次の 1 値で、傾きを決めるときだけ読む。
fn widen(out: &mut [u8], (small, next): (&[u8], u8), shift: u32) {
    let size = 1_usize << shift;
    let half = size / 2;
    let point = |at: usize| i32::from(small.get(at).copied().absent(Absent::PastEnd, next)) << 7;
    let slope = |at: usize| wrapped(point(at.saturating_add(1)).wrapping_sub(point(at)) >> shift);
    let first = half.min(out.len());
    let back = wrapped(slope(0).wrapping_neg());
    let mut value = clamped(point(0), back / 2);
    for slot in out.iter_mut().take(first).rev() {
        *slot = whole_part(value);
        value = clamped(value, back);
    }
    let start = half.min(out.len().saturating_sub(1));
    if first.saturating_sub(1) >= out.len().saturating_sub(1) {
        return;
    }
    let mut position = start;
    let mut last = back;
    for index in 0..small.len().saturating_sub(1) {
        last = slope(index);
        let mut value = point(index).wrapping_add(last / 2) & 0xFFFF;
        for slot in out.iter_mut().skip(position).take(size) {
            *slot = whole_part(value);
            value = value.wrapping_add(last);
        }
        position = position.saturating_add(size).min(out.len());
    }
    if start >= out.len().saturating_sub(1) {
        return;
    }
    let mut value = clamped(point(small.len().saturating_sub(1)), last / 2);
    for slot in out.iter_mut().skip(position) {
        *slot = whole_part(value);
        value = clamped(value, last);
    }
}

/// `values` を `kernel` でぼかす。
pub(super) fn blur(values: &mut [u8], kernel: &Kernel, edge: bool) {
    if !kernel.shrinks() {
        let (out, _) = convolve(values, kernel, edge);
        values.copy_from_slice(&out);
        return;
    }
    let size = 1_usize << kernel.shift;
    let down: Vec<u8> = values
        .chunks(size)
        .map(|block| {
            let (sum, count) = block.iter().fold((0_u32, 0_u32), |(sum, count), &value| (sum.saturating_add(u32::from(value)), count.saturating_add(1)));
            low_byte(sum.checked_div(count).absent(Absent::Empty, 0))
        })
        .collect();
    let (small, extra) = convolve(&down, kernel, edge);
    widen(values, (&small, extra), kernel.shift);
}
