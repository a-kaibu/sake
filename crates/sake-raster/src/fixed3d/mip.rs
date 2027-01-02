//! 小さい段 (ミップ) の選び方。
//!
//! 節: D3D8.TEX.LOD (足跡の長い方の長さの二乗に 2 の (D3DTSS_MIPMAPLODBIAS × 2) 乗を掛け、底 2 の対数の半分 (仮数の対数は級数の初めの二項) を D3DTSS_MAXMIPLEVEL と一番小さい段で
//! 止めた位置。どの値も単精度へ丸める。位置が 0 以下なら MAGFILTER、他は MINFILTER で読む)、D3D8.TEX.MIPS (位置を 1/32 へ丸め (半分は偶数)、段の間の割合が 4/32 より小さければ前の段だけ、
//! 28/32 より大きければ次の段だけを読む)。

use super::texture::Filter;
use sake_mem::guest::host_len;
use crate::single::{floor_i32, narrow};

/// 段の間の割合の分け方。
pub(super) const PARTS: u32 = 32;

/// 小さい段の読み方。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mips {
    /// 縮める画素の、標本の取り方 (D3DTSS_MINFILTER)。
    pub filter: Filter,
    /// 二つの段を混ぜるか (D3DTEXF_LINEAR)。混ぜなければ一番近い段。
    pub blends: bool,
    /// 位置に足す値 (D3DTSS_MIPMAPLODBIAS)。
    pub bias: f32,
    /// 読む一番大きい段の番号 (D3DTSS_MAXMIPLEVEL)。
    pub least: f32,
    /// 一番小さい段の番号。
    pub last: u8,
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

/// 二乗の値の、底を 2 とする対数の半分。
///
/// # 契約
/// - 後: 仮数の対数は、和で差を割った値の級数の初めの二項。0 と無限大も、指数の桁のとおりに分ける @test(sake::guests d3d8mip::the_default_host_matches_windows)
fn level(square: f32) -> f32 {
    let bits = square.to_bits();
    let [_, _, _, power] = (bits << 1).to_le_bytes();
    let fraction = f64::from(f32::from_bits(bits & 0x7F_FFFF | 0x3F80_0000));
    let share = (fraction - 1.0) / (fraction + 1.0);
    narrow((f64::from(power) - 127.0) / 2.0 + (share + share * share * share / 3.0) / core::f64::consts::LN_2)
}

impl Mips {
    /// 足跡の長さの二乗が `square` (一番大きい段のテクセルの単位) の画素の読む段。
    ///
    /// # 契約
    /// - 後: 冒頭の規則の段。番号は一番小さい段まで。混ぜるなら次の段も @test(sake::guests d3d8mip::the_default_host_matches_windows) @kani(fixed3d_seats)
    pub(super) fn seat(self, square: f32) -> Seat {
        // 偏りが 0 なら掛ける値は 1。指数の呼び出しは画素ごとに走るので、偏りのあるときだけする。
        let scaled = if self.bias == 0.0 { square } else { square * narrow(libm::exp2(2.0 * f64::from(self.bias))) };
        self.settled(level(scaled))
    }

    /// 段の間の位置 `place` の画素の読む段。
    ///
    /// # 契約
    /// - 後: 端で止めた位置の段 @kani(fixed3d_seats)
    pub(super) fn settled(self, place: f32) -> Seat {
        let place = place.max(self.least).min(f32::from(self.last));
        let steps = floor_i32((f64::from(place) * f64::from(PARTS)).round_ties_even()).unsigned_abs();
        let (whole, part) = (steps / PARTS, steps % PARTS);
        let (up, part) = match (self.blends, part) {
            (true, 0..4) | (false, 0..16) => (0, 0),
            (true, 4..=28) => (0, part),
            _ => (1, 0),
        };
        Seat { level: host_len(whole.saturating_add(up)), part, shrunk: place > 0.0 }
    }
}
