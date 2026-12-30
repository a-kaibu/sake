//! 字の平滑化の形と、その形の画素の範囲。
//!
//! 字の幅の関数の答える前後の隙間は、字をどう描くかで変わる。描く形はフォントの品質と、DC の選んでいる面の画素の深さで決まるが、
//! ClearType の品質のフォントは、16 ビット以上の面を選んでいる間に一度使うと、浅い面へ替えても、他のフォントを選ぶまで ClearType のまま残る
//! (CI の Windows で測った。guest/textink.golden と guest/textkeep.golden)。機械のフォントの仮名や漢字を描くか寸法を読むだけの使い方は、
//! 残すときと残さないときがある ([`Trace::Unsettled`]。guest/textfade.golden)。

use core::ops::Range;
use sake_raster::division::{ceil_div, floor_div};
use sake_save::Save;

use crate::state::Trace;

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

/// ClearType の形になりうる lfQuality。
pub const CLEARTYPE_QUALITIES: [u8; 5] = [0, 1, 2, 5, 6];
/// lfQuality の ANTIALIASED_QUALITY。
pub const ANTIALIASED: u8 = 4;
/// lfQuality の NONANTIALIASED_QUALITY。
pub const NONANTIALIASED: u8 = 3;

/// 字の画素の作り方。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Smooth {
    /// 白黒。
    Bilevel,
    /// 灰色 (画素の横と縦を 4 つに分けて数える)。
    Gray,
    /// ClearType (画素の横を 6 つに分けて数える)。
    Clear,
}

/// 字の作り方が決まらない訳。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unsmooth {
    /// DC でないか、生きたフォントでないか、測っていない品質。
    Unmeasured,
    /// ClearType の品質の浅い面で、跡が [`Trace::Unsettled`]。
    Unsettled,
}

/// 文字列を描くか寸法を読む使い方が、機械のフォントに残す跡。
///
/// # 契約
/// - 後: 全ての文字が U+2026 までなら [`Trace::Kept`]、仮名や漢字があれば [`Trace::Unsettled`] @kani(gdi_text_trace) @test(sake::gdi gdi::machine_font_traces_match_windows_until_kana_is_drawn)
#[must_use]
pub fn text_trace(units: &[u16]) -> Trace {
    if units.iter().all(|unit| *unit <= 0x2026) { Trace::Kept } else { Trace::Unsettled }
}

/// A の関数のバイトの [`text_trace`]。
///
/// # 契約
/// - 後: ASCII だけなら [`Trace::Kept`]、他は字がコードページで変わるので [`Trace::Unsettled`] @test(sake::guests textkeep::the_default_host_matches_windows)
#[must_use]
pub const fn bytes_trace(bytes: &[u8]) -> Trace {
    if bytes.is_ascii() { Trace::Kept } else { Trace::Unsettled }
}

impl Smooth {
    /// 品質 `quality` のフォントを、色の深い面 (`deep`) か、使った跡 `trace` のある後に使うときの形。
    ///
    /// # 契約
    /// - 拒む: 測っていない品質なら [`Unsmooth::Unmeasured`]、ClearType の品質の浅い面で跡が [`Trace::Unsettled`] なら [`Unsmooth::Unsettled`]
    /// - 後: NONANTIALIASED はいつも白黒、ANTIALIASED は深い面だけ灰色、ClearType の品質は深い面か使った後なら ClearType、他は白黒 @kani(gdi_smooth_forms) @test(sake::guests textkeep::the_default_host_matches_windows)
    #[flux_rs::spec(fn(u8, bool, Trace) -> Result<Smooth, Unsmooth>)]
    pub fn of(quality: u8, deep: bool, trace: Trace) -> Result<Smooth, Unsmooth> {
        if quality == NONANTIALIASED || quality == ANTIALIASED && !deep {
            Ok(Smooth::Bilevel)
        } else if quality == ANTIALIASED {
            Ok(Smooth::Gray)
        } else if CLEARTYPE_QUALITIES.contains(&quality) {
            match (deep, trace) {
                (true, _) | (false, Trace::Kept) => Ok(Smooth::Clear),
                (false, Trace::Fresh) => Ok(Smooth::Bilevel),
                (false, Trace::Unsettled) => Err(Unsmooth::Unsettled),
            }
        } else {
            Err(Unsmooth::Unmeasured)
        }
    }

    /// 1/64 画素の左端 `least` から右端 `most` までの輪郭の灯す、画素の列の範囲 (右端は次の列)。
    ///
    /// # 契約
    /// - 拒む: 溢れれば `None`
    /// - 後: 白黒は画素の真ん中、灰色は画素の 4 つに分けた真ん中、ClearType は 6 つに分けた真ん中が、両端を含めて輪郭の中に入る画素の範囲 @kani(gdi_glyph_edges) @test(sake::guests textink::the_default_host_matches_windows)
        #[must_use]
    pub fn columns(self, Range { start: least, end: most }: Range<i64>) -> Option<(i64, i64)> {
        let parts: i64 = match self {
            Smooth::Bilevel => 1,
            Smooth::Gray => 4,
            Smooth::Clear => 6,
        };
        // 標本 k の真ん中は (2k + 1) / (2 parts) 画素で、128 parts を掛けて比べる。
        let scaled = |at: i64| at.checked_mul(parts)?.checked_mul(2);
        let first = ceil_div(scaled(least)?.checked_sub(64)?, 128);
        let last = floor_div(scaled(most)?.checked_sub(64)?, 128);
        Some((floor_div(first, parts), floor_div(last, parts).checked_add(1)?))
    }
}

