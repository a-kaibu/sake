//! フォント (GpFont) の値と、面の字を書式のために変えるかの決め方。
//!
//! フォントは族を借りない: 族が無くなった後でフォントの寸法を使えば `UnknownObject` で止まる (Windows は空けたメモリを読む)。

use sake_font::sysface::Face;
use sake_gdiplus_rules::decoration::{Mark, Metric, mark};
use sake_gdiplus_rules::page::Length;
use sake_save::Save;
use sake_vector::real::Real;

pub mod calls;
pub mod logfont;
#[cfg(kani)]
mod logfont_proofs;
#[cfg(kani)]
mod proofs;

/// 画面の点 (UnitDisplay)。フォントの大きさには使えない。
const DISPLAY: u32 = 1;
/// 単位の番号の最大 (UnitMillimeter)。
const LAST_UNIT: u32 = 6;
/// 太字の書式 (FontStyleBold)。
pub const BOLD: u32 = 1;
/// 斜体の書式 (FontStyleItalic)。
pub const ITALIC: u32 = 2;
/// 下線の書式 (FontStyleUnderline)。
pub const UNDERLINE: u32 = 4;
/// 打ち消し線の書式 (FontStyleStrikeout)。
pub const STRIKEOUT: u32 = 8;
/// fsSelection の ITALIC。
const ITALIC_FACE: u16 = 1;
/// fsSelection の BOLD。
const BOLD_FACE: u16 = 0x20;
/// 太らせる面の太さ (OS/2 の usWeightClass)。
const PLAIN_WEIGHTS: std::ops::RangeInclusive<u16> = 350..=500;

/// フォント。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Font {
    /// 族のポインタ。
    pub(crate) family: u32,
    /// em の大きさ。0 以下の数はない (NaN はある)。
    pub(crate) size: Real,
    /// 書式。確かめないので、`FontStyle` に無いビットもある。
    pub(crate) style: u32,
    /// 大きさの単位 (`GpUnit`)。
    pub(crate) unit: u32,
}

impl Font {
    /// 族 `family` の、単位 `unit` で em の大きさが `size` のフォント。
    ///
    /// # 契約
    /// - 拒む: 大きさが 0 以下か、単位が 1 (UnitDisplay) か 6 より大きければ `None` @kani(gdiplus_font_sizes)
    /// - 後: 値をそのまま持つ @test(sake::guests gdipfont::the_default_host_matches_windows)
    pub(crate) const fn of(family: u32, size: Real, style: u32, unit: u32) -> Option<Font> {
        if size.at_most(Real::ZERO) || unit == DISPLAY || unit > LAST_UNIT { None } else { Some(Font { family, size, style, unit }) }
    }

    /// 単位の付いた大きさ。
    pub(crate) const fn length(&self) -> Length {
        Length { value: self.size, unit: self.unit }
    }

    /// 長さ 1 の画素の数が `dots` の描く先の、長さの単位での em の大きさ。
    ///
    /// # 契約
    /// - 後: World と Pixel の単位は描く先によらない @test(sake::guests gdipfont::the_default_host_matches_windows) @test(sake::guests gdipsize::the_default_host_matches_windows)
    #[must_use]
    pub fn sized(&self, dots: Real) -> Real {
        self.length().sized(dots)
    }

    /// 族のポインタ。
    #[must_use]
    pub const fn owner(&self) -> u32 {
        self.family
    }

    /// 面 `face` の字を、書式のために変えて描くか。
    ///
    /// # 契約
    /// - 後: 太らせるか、斜体でない面を傾けるなら真 @kani(gdiplus_font_decorations)
    #[must_use]
    pub fn is_decorated(&self, face: &Face) -> bool {
        is_restyled(self.style, face.outline.selection, face.weight)
    }

    /// 面 `face` の字を、書式のために傾けて描くか。
    ///
    /// # 契約
    /// - 後: 書式が斜体で、面が斜体でなければ真 @kani(gdiplus_font_decorations)
    #[must_use]
    pub const fn slants(&self, face: &Face) -> bool {
        is_slanted(self.style, face.outline.selection)
    }

    /// 面 `face` の字に引く下線と打ち消し線。
    ///
    /// # 契約
    /// - 後: 書式にある線だけ、post の下線と OS/2 の打ち消し線の寸法 @test(sake::guests gdipdeco::the_default_host_matches_windows)
    #[must_use]
    pub fn marks(&self, face: &Face) -> [Option<Mark>; 2] {
        let ([above, thickness], [size, position]) = (face.outline.underline, face.outline.strikeout);
        [mark(self.style & UNDERLINE != 0, Metric { above, thickness }), mark(self.style & STRIKEOUT != 0, Metric { above: position, thickness: size })]
    }

    /// 面 `face` の字を太らせるか。
    ///
    /// # 契約
    /// - 後: 書式が太字で、面が普通の太さなら真。斜体の面は、書式も斜体のときだけ @kani(gdiplus_font_decorations) @test(sake::guests gdipmeas::the_default_host_matches_windows)
    #[must_use]
    pub fn emboldens(&self, face: &Face) -> bool {
        is_emboldened(self.style, face.outline.selection, face.weight)
    }
}

/// 書式 `style` が、fsSelection が `selection` で太さが `weight` の面を太らせるか。
///
/// # 契約
/// - 後: 太字の書式で、面が普通の太さの太字でない面なら真。斜体の面は、書式も斜体のときだけ @kani(gdiplus_font_decorations)
fn is_emboldened(style: u32, selection: u16, weight: u16) -> bool {
    let slanted = selection & ITALIC_FACE == 0 || style & ITALIC != 0;
    style & BOLD != 0 && selection & BOLD_FACE == 0 && slanted && PLAIN_WEIGHTS.contains(&weight)
}

/// 書式 `style` が、fsSelection が `selection` の面の字を傾けるか。
///
/// # 契約
/// - 後: 斜体の書式で、面が斜体でなければ真 @kani(gdiplus_font_decorations)
const fn is_slanted(style: u32, selection: u16) -> bool {
    style & ITALIC != 0 && selection & ITALIC_FACE == 0
}

/// 書式 `style` が、fsSelection が `selection` で太さが `weight` の面の字を変えるか。
///
/// # 契約
/// - 後: 太らせるか、斜体でない面を傾けるなら真 @kani(gdiplus_font_decorations)
fn is_restyled(style: u32, selection: u16, weight: u16) -> bool {
    is_slanted(style, selection) || is_emboldened(style, selection, weight)
}
