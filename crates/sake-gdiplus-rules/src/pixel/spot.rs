//! 行の中の画素の読み書き。8 ビットより小さい画素はバイトの上のビットから並ぶ。

#[cfg(kani)]
mod proofs;

use sake_num::host_len;

use crate::pixel::format::PixelFormat;

/// 行の中の画素の場所。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Spot {
    /// 始めのバイト。
    at: usize,
    /// バイトの数。
    bytes: usize,
    /// バイトの中の、画素の一番下のビット。
    shift: u32,
    /// 画素の使うビット (`shift` だけ右へ動かした後)。
    mask: u8,
}

/// `index` 番目の画素の場所。
///
/// # 契約
/// - 拒む: 画素の大きさが無いか、位置が 32 ビットに収まらなければ `None`
/// - 後: 8 ビットより小さい画素はバイトの上のビットから並び、他はバイトの境から始まる @kani(gdiplus_pixels_stay_apart)
///
/// 篩型で絞らない: 位置はどの値でも
fn spot(format: PixelFormat, index: u32) -> Option<Spot> {
    match format.bits() {
        0 => None,
        bits @ 1..8 => {
            let bit = index.checked_mul(bits)?;
            let mask = u8::MAX.checked_shr(8u32.checked_sub(bits)?)?;
            Some(Spot { at: host_len(bit / 8), bytes: 1, shift: 8u32.checked_sub(bits)?.checked_sub(bit % 8)?, mask })
        }
        bits => Some(Spot { at: host_len(index.checked_mul(bits / 8)?), bytes: host_len(bits / 8), shift: 0, mask: u8::MAX }),
    }
}

/// 行 `row` の `index` 番目の画素の値。
///
/// # 契約
/// - 拒む: 行の外なら `None`
/// - 後: 小さい端のバイトから並べた値 @kani(gdiplus_pixels_stay_apart)
///
/// 篩型で絞らない: 位置はどの値でも
#[must_use]
pub fn pixel(format: PixelFormat, row: &[u8], index: u32) -> Option<u64> {
    let Spot { at, bytes, shift, mask } = spot(format, index)?;
    let mut value = [0; 8];
    for (to, from) in value.iter_mut().zip(row.get(at..at.checked_add(bytes)?)?) {
        *to = from.checked_shr(shift)? & mask;
    }
    Some(u64::from_le_bytes(value))
}

/// 行 `row` の `index` 番目の画素を `value` にする。
///
/// # 契約
/// - 拒む: 行の外なら `None`
/// - 後: その画素は `value` の、画素のビット数の下の方のビット。他の画素は変えない @kani(gdiplus_pixels_stay_apart)
/// - 変える: row
/// - 失敗: 変えうる row — 場所を求めてから書くので、実際には何も変えない
///
/// 篩型で絞らない: 位置と値はどの値でも
#[flux_rs::spec(fn(PixelFormat, &mut [u8], u32, u64) -> Option<()>)]
pub fn set_pixel(format: PixelFormat, row: &mut [u8], index: u32, value: u64) -> Option<()> {
    let Spot { at, bytes, shift, mask } = spot(format, index)?;
    for (to, from) in row.get_mut(at..at.checked_add(bytes)?)?.iter_mut().zip(value.to_le_bytes()) {
        *to = *to & !mask.checked_shl(shift)? | (from & mask).checked_shl(shift)?;
    }
    Some(())
}
