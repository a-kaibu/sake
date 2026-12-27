//! 行の写しと貼り付け。

use super::*;

/// 8 ビット未満の画素の 1 行の左右反転。
///
/// Windows の 4 ビットの反転は、端数の半分のバイトを元の行のまま残し、2 画素の組の数 (幅の半分) が奇数なら
/// 真ん中の組を書き換えない。1 ビットと 2 ビットは端数のビットを 0 にする。
///
/// # 契約
/// - 後: 長さは `line` と同じ @test(narrow_turns_match_windows)
pub(super) fn mirrored_line(bits: u8, width: u32, line: &[u8]) -> Vec<u8> {
    let mut cells = spread(bits, width, line);
    cells.reverse();
    let mut out = pack(bits, width, &cells);
    if bits == 4 {
        if width % 2 == 1
            && let (Some(last), Some(&old)) = (out.last_mut(), line.last())
        {
            *last |= old & 0x0f;
        }
        let pairs = index(width / 2);
        if pairs % 2 == 1
            && let (Some(middle), Some(&old)) = (out.get_mut(pairs / 2), line.get(pairs / 2))
        {
            *middle = old;
        }
    }
    out
}

/// 詰めた 8 ビット未満の画素を、1 バイトに一つずつ広げる。
///
/// # 契約
/// - 後: 行ごとに `width` 個の値 @test(turns_match_the_measured_pictures)
pub(super) fn spread(bits: u8, width: u32, source: &[u8]) -> Vec<u8> {
    let bits = u32::from(bits.clamp(1, 8));
    let row = index(width).wrapping_mul(index(bits)).div_ceil(8).max(1);
    let mask = u8::MAX.unbounded_shr(8_u32.wrapping_sub(bits));
    let mut out = Vec::new();
    for line in source.chunks(row) {
        let end = out.len().saturating_add(index(width));
        for &byte in line {
            let mut byte = byte;
            for _ in 0..8 / bits.at_least_one() {
                byte = byte.rotate_left(bits);
                if out.len() < end {
                    out.push(byte & mask);
                }
            }
        }
    }
    out
}

/// 1 バイトに一つずつの画素を詰める。
///
/// # 契約
/// - 後: 行ごとに詰めた画素。端数のビットは 0 @test(turns_match_the_measured_pictures)
pub(super) fn pack(bits: u8, width: u32, source: &[u8]) -> Vec<u8> {
    let bits = u32::from(bits.clamp(1, 8));
    let per = 8 / bits.at_least_one();
    let mut out = Vec::new();
    for line in source.chunks(index(width).max(1)) {
        for group in line.chunks(index(per)) {
            let mut byte = 0_u8;
            for at in 0..index(per) {
                byte = byte.unbounded_shl(bits) | group.get(at).copied().absent(Absent::PastEnd, 0);
            }
            out.push(byte);
        }
    }
    out
}

/// 行の中の、続いた列。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Columns {
    /// 始めの列。
    pub x: u32,
    /// 列の数。
    pub width: u32,
}

/// 詰めた一行 `source` の `x` 番目の画素から、`target` の先頭へ `width` 個の画素を写す。
///
/// 始まりがバイトの境目なら、端数のビットも含むバイトをそのまま写す。境目でなければ、`target` の端数のビットは変えない。
///
/// # 契約
/// - 拒む: `source` か `target` が足りなければ `None`
/// - 後: 画素の写し @test(rows_copy_from_any_pixel) @kani(shifted_bytes_join_their_neighbors)
/// - 失敗: 何も変えない @test(short_rows_are_refused)
#[must_use]
#[flux_rs::spec(fn(Format, &[u8], Columns, &mut [u8]) -> Option<()>)]
pub fn copy_row(format: Format, source: &[u8], Columns { x, width }: Columns, target: &mut [u8]) -> Option<()> {
    let first = u64::from(x).wrapping_mul(u64::from(format.bits()));
    let bytes = usize::try_from(format.row_bytes(width)).ok()?;
    let source = source.get(usize::try_from(first / 8).ok()?..)?;
    let target = target.get_mut(..bytes)?;
    let shift = u32::try_from(first % 8).ok()?;
    if shift == 0 {
        target.copy_from_slice(source.get(..bytes)?);
        return Some(());
    }
    // 読むのは、最後の画素の入るバイトまで。
    let read = usize::try_from(u64::from(width).wrapping_mul(u64::from(format.bits())).wrapping_add(u64::from(shift)).div_ceil(8)).ok()?;
    let source = source.get(..read)?;
    let last_bits = last_mask(format, width);
    let kept = target.last().copied();
    for (at, out) in target.iter_mut().enumerate() {
        *out = joined(source.get(at).copied().absent(Absent::PastEnd, 0), source.get(at.wrapping_add(1)).copied().absent(Absent::PastEnd, 0), shift);
    }
    if let (Some(last), Some(kept)) = (target.last_mut(), kept) {
        *last = (*last & last_bits) | (kept & !last_bits);
    }
    Some(())
}

/// 一行の最後のバイトの、画素の入るビット。
///
/// # 契約
/// - 後: 端数が無ければ 0xff @test(rows_copy_from_any_pixel)
#[must_use]
pub fn last_mask(format: Format, width: u32) -> u8 {
    // 幅の桁あふれは 8 の倍数だけ動かすので、端数は変わらない。
    let bits = width.wrapping_mul(u32::from(format.bits())) % 8;
    if bits == 0 { u8::MAX } else { !u8::MAX.unbounded_shr(bits) }
}

/// 二つのバイトを並べた 16 ビットの、上から `shift` ビット目からの 8 ビット。
///
/// # 契約
/// - 前: `shift` は 8 以下
/// - 後: 上のバイトの残りと下のバイトの頭を継いだ値 @kani(shifted_bytes_join_their_neighbors)
pub(super) const fn joined(high: u8, low: u8, shift: u32) -> u8 {
    let [out, _] = u16::from_be_bytes([high, low]).unbounded_shl(shift).to_be_bytes();
    out
}

/// 詰めた一行 `source` の先頭から `width` 個の画素を、`target` の `x` 番目の画素から写す ([`copy_row`] の逆)。
///
/// # 契約
/// - 拒む: `source` か `target` が足りなければ `None`
/// - 後: 画素の写し。`target` のほかの画素のビットは変えない @test(rows_paste_at_any_pixel)
/// - 失敗: 何も変えない @test(short_rows_are_refused)
#[must_use]
#[flux_rs::spec(fn(Format, &[u8], Columns, &mut [u8]) -> Option<()>)]
pub fn paste_row(format: Format, source: &[u8], Columns { x, width }: Columns, target: &mut [u8]) -> Option<()> {
    let first = u64::from(x).wrapping_mul(u64::from(format.bits()));
    let count = u64::from(width).wrapping_mul(u64::from(format.bits()));
    let source = source.get(..usize::try_from(count.div_ceil(8)).ok()?)?;
    let shift = u32::try_from(first % 8).ok()?;
    let touched = usize::try_from(count.wrapping_add(u64::from(shift)).div_ceil(8)).ok()?;
    let target = target.get_mut(usize::try_from(first / 8).ok()?..)?.get_mut(..touched)?;
    // 触れるバイトの、始まりより前のビットと終わりより後のビットを残す。
    let last = shift.wrapping_add(u32::try_from(count % 8).ok()?) % 8;
    let (head, tail) = (u8::MAX.unbounded_shr(shift), if last == 0 { u8::MAX } else { !u8::MAX.unbounded_shr(last) });
    let ends = touched.wrapping_sub(1);
    let mut before = 0_u8;
    for (at, out) in target.iter_mut().enumerate() {
        let next = source.get(at).copied().absent(Absent::PastEnd, 0);
        // 並びを `shift` だけ後ろへずらす: 前のバイトの下のビットと、今のバイトの上のビット。
        let shifted = joined(before, next, 8_u32.wrapping_sub(shift));
        let mask = (if at == 0 { head } else { u8::MAX }) & (if at == ends { tail } else { u8::MAX });
        *out = (shifted & mask) | (*out & !mask);
        before = next;
    }
    Some(())
}
