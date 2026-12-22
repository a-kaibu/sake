//! 小さい段 (ミップ) の選び方。
//!
//! 節: D3D8.TEX.LOD (単精度で、足跡の長い方の長さの底 2 の対数に D3DTSS_MIPMAPLODBIAS を足し、D3DTSS_MAXMIPLEVEL と一番小さい段で止めた位置。
//! 位置が 0 以下なら MAGFILTER、他は MINFILTER で読む)、D3D8.TEX.MIPS (位置を 1/32 へ丸め (半分は小さい方)、段の間の割合が 4/32 より小さければ前の段だけ、
//! 28/32 より大きければ次の段だけを読む)。

use super::texture::Filter;
use crate::guest::host_len;
use crate::win::single::{floor_i32, narrow};

/// 段の間の割合の分け方。
pub(super) const PARTS: u32 = 32;

/// 小さい段の読み方。
#[derive(Clone, Copy, Debug, PartialEq)]
pub(in crate::win) struct Mips {
    /// 縮める画素の、標本の取り方 (D3DTSS_MINFILTER)。
    pub(in crate::win) filter: Filter,
    /// 二つの段を混ぜるか (D3DTEXF_LINEAR)。混ぜなければ一番近い段。
    pub(in crate::win) blends: bool,
    /// 位置に足す値 (D3DTSS_MIPMAPLODBIAS)。
    pub(in crate::win) bias: f32,
    /// 読む一番大きい段の番号 (D3DTSS_MAXMIPLEVEL)。
    pub(in crate::win) least: u8,
}

/// 読む段。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Seat {
    /// 段の番号。
    pub(super) level: usize,
    /// 次の段を混ぜる割合 ([`PARTS`] が全て)。
    pub(super) part: u32,
    /// 縮める画素か。
    pub(super) shrunk: bool,
}

/// 底を 2 とする対数の、整数の部分と残り。
///
/// # 契約
/// - 後: 残りは 1 以上 2 未満の仮数の対数。0 と無限大も、指数の桁のとおりに分ける @test(sake::guests d3d8mip::the_default_host_matches_windows)
///
/// 篩型で絞らない: 値はどの値でも (ビットのまま読む)
#[flux_rs::spec(fn(f32) -> (f32, f32))]
fn logarithm(value: f32) -> (f32, f32) {
    let bits = value.to_bits();
    let [_, _, _, high] = (bits << 1).to_le_bytes();
    (f32::from(high) - 127.0, narrow(libm::log2(f64::from(f32::from_bits(bits & 0x7F_FFFF | 0x3F80_0000)))))
}

impl Mips {
    /// 足跡の長さが `value` の `share` 乗 (一番大きい段のテクセルの単位) の画素の読む段。`last` は一番小さい段の番号。
    ///
    /// # 契約
    /// - 後: 冒頭の規則の段。番号は `last` 以下で、混ぜるなら次の段も `last` 以下 @test(sake::guests d3d8mip::the_default_host_matches_windows) @kani(fixed3d_seats)
    ///
    /// 篩型で絞らない: 長さはどの値でも (段の端で止まる)
    #[flux_rs::spec(fn(Self, (f32, f32), usize) -> Seat)]
    pub(super) fn seat(self, (value, share): (f32, f32), last: usize) -> Seat {
        let (power, rest) = logarithm(value);
        self.settled((power * share + self.bias) + rest * share, last)
    }

    /// 段の間の位置 `place` の画素の読む段。
    ///
    /// # 契約
    /// - 後: 端で止めた位置の段 @kani(fixed3d_seats)
    ///
    /// 篩型で絞らない: 位置はどの値でも (段の端で止まる)
    #[flux_rs::spec(fn(Self, f32, usize) -> Seat)]
    pub(super) fn settled(self, place: f32, last: usize) -> Seat {
        let deepest = u8::try_from(last).unwrap_or(u8::MAX);
        let place = place.max(f32::from(self.least)).min(f32::from(deepest));
        // 半分は小さい方へ丸める。
        let steps = floor_i32(0.5 - f64::from(place) * f64::from(PARTS)).unsigned_abs();
        let (whole, part) = (steps / PARTS, steps % PARTS);
        let (up, part) = match (self.blends, part) {
            (true, 0..4) | (false, 0..16) => (0, 0),
            (true, 4..=28) => (0, part),
            _ => (1, 0),
        };
        Seat { level: host_len(whole.saturating_add(up)), part, shrunk: place > 0.0 }
    }
}
