//! 自然な測り方 (useGdiNatural) の字の送り幅の画素の数。
//!
//! 決まりは CI の Windows の GetGdiCompatibleGlyphMetrics で測った (docs/measured/dwrite.md)。

use super::Cell;
use sake_font::bytecode::Ppem;
use sake_font::sysface::{Face, FontFile};
use std::ops::RangeInclusive;

/// gasp の GASP_GRIDFIT。
const GRIDFIT: u16 = 1;

/// 面 `face` の字 `cell` が、どの書体でも自然な測り方の幅を [`unhinted_natural`] で決められる字なら、prep がこの大きさのグリフの命令を止めるか。
///
/// # 契約
/// - 拒む: 命令を持つグリフ、埋め込みのビットマップのある大きさ、読めないグリフか実行できない prep なら `None`
/// - 後: [`FontFile::inhibits_instructions`] の値 @test(glyphs_without_instructions_need_no_measured_table)
#[must_use]
pub fn unhinted(file: &FontFile, face: &Face, Cell { glyph, ppem }: Cell) -> Option<bool> {
    if face.has_strike(u32::from(ppem)) || !file.is_plain_glyph(face, glyph)? {
        return None;
    }
    file.inhibits_instructions(face, ppem)
}

/// em の単位の送り幅。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Proportion {
    /// 送り幅 (em の単位)。
    pub units: u16,
    /// em の単位。
    pub upm: u16,
}

/// 命令で動かないグリフの、自然な測り方の送り幅の画素の数。`instructions_off` は prep がグリフの命令を止めるか。
///
/// 送り幅を 1/64 画素に丸め、prep が命令を止める 2 ppem 以上の他は 1/12 画素を経て、整数の画素に丸める (どの丸めも半分は上へ)。CI の Windows の
/// 全ての書体の、命令の無いグリフの、埋め込みのビットマップの無い大きさで一致する (docs/measured/dwrite.md)。
///
/// # 契約
/// - 拒む: em の単位が 0 か、画素の数が 16 ビットを越えれば `None`
/// - 後: 比例の幅と 1 画素より離れない整数の画素の数 @test(unhinted_widths_round_through_twelfths)
#[must_use]
pub fn unhinted_natural(Proportion { units, upm }: Proportion, ppem: u16, instructions_off: bool) -> Option<u16> {
    let upm = u64::from(upm);
    let fine = u64::from(units).checked_mul(u64::from(ppem))?.checked_mul(64)?.checked_add(upm / 2)?.checked_div(upm)?;
    if instructions_off && ppem >= 2 {
        u16::try_from(fine.checked_add(32)? / 64).ok()
    } else {
        twelfths(fine)
    }
}

/// 1/64 画素の長さを、1/12 画素を経て整数の画素にする (どの丸めも半分は上へ)。
fn twelfths(fine: u64) -> Option<u16> {
    u16::try_from((fine.checked_mul(12)?.checked_add(32)? / 64).checked_add(6)? / 12).ok()
}

/// 自然な測り方の幅の決め方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Natural {
    /// 字の命令が幅を動かさない大きさ: [`unhinted_natural`]。
    Proportional {
        /// prep がグリフの命令を止めるか。
        instructions_off: bool,
    },
    /// 字の命令を実行して決めた画素の数。
    Instructed(u16),
}

/// 自然な測り方の幅を Windows 実機で測った書体。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MeasuredFace {
    /// Segoe UI。
    SegoeUi,
    /// Microsoft Sans Serif。
    SansSerif,
    /// MS PGothic と MS UI Gothic。
    Gothic,
    /// Verdana。
    Verdana,
    /// Meiryo と Meiryo UI。
    Meiryo,
}

impl MeasuredFace {
    /// 英語の家族の名前が `english` の書体が、測った書体ならそれ。
    ///
    /// # 契約
    /// - 後: 測った 7 つの家族の名前だけに答える @test(only_the_measured_families_are_named)
    #[must_use]
    pub fn named(english: &[u16]) -> Option<Self> {
        [("Segoe UI", Self::SegoeUi), ("Microsoft Sans Serif", Self::SansSerif), ("MS PGothic", Self::Gothic), ("MS UI Gothic", Self::Gothic), ("Meiryo", Self::Meiryo), ("Meiryo UI", Self::Meiryo), ("Verdana", Self::Verdana)]
            .into_iter()
            .find(|(name, _)| name.encode_utf16().eq(english.iter().copied()))
            .map(|(_, face)| face)
    }

    /// 測った ppem の範囲。
    const fn sizes(self) -> RangeInclusive<u16> {
        match self {
            Self::SegoeUi | Self::SansSerif | Self::Gothic | Self::Verdana => 1..=128,
            Self::Meiryo => 6..=64,
        }
    }

    /// 字 `cell` の自然な測り方の幅の決め方。`classic` は白黒の描画の幅。測った大きさの外か、命令を実行できなければ `None`。
    ///
    /// MS PGothic の埋め込みのビットマップのある大きさは classic の幅。Meiryo は比例の幅で、格子への合わせを飛ばすのは gasp が合わせない 8 ppem まで。
    pub(super) fn natural(self, file: &FontFile, face: &Face, Cell { glyph, ppem }: Cell, classic: Option<u16>) -> Option<Natural> {
        if !self.sizes().contains(&ppem) {
            return None;
        }
        match self {
            Self::Meiryo => {
                let gridfit = face.behavior(u32::from(ppem)).is_some_and(|behavior| behavior & GRIDFIT != 0);
                Some(Natural::Proportional { instructions_off: !gridfit && ppem <= 8 })
            }
            Self::Gothic if face.has_strike(u32::from(ppem)) => classic.map(Natural::Instructed),
            Self::SegoeUi | Self::SansSerif | Self::Gothic | Self::Verdana => {
                if file.inhibits_instructions(face, ppem)? {
                    return Some(Natural::Proportional { instructions_off: true });
                }
                let size = Ppem { wide: u32::from(ppem), tall: u32::from(ppem) };
                let advance = file.natural_instructed_advance(face, glyph, size)?;
                twelfths(u64::from(advance)).map(Natural::Instructed)
            }
        }
    }
}

#[cfg(test)]
mod tests;
