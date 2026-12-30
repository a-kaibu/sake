//! 文章の字の種類と、文字の滑らかさ。

use sake_gdiplus_rules::text::SPACE;
use sake_save::Save;

use super::MARK;

/// アクセス キーの印を分けた一字。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Sign {
    /// そのままの字。
    Plain(u16),
    /// 印の後ろの空白。
    Held,
    /// 印。
    Mark,
}

/// 文章 `units` の字。`hotkeys` なら `&` を印として読む。
///
/// # 契約
/// - 後: 印の後ろの `&` は字、空白は行の終わりでも幅に数える空白 @test(sake::guests gdiplay::the_default_host_matches_windows)
pub(super) fn signs(units: &[u16], hotkeys: bool) -> Vec<Sign> {
    let mut marked = false;
    let mut found = Vec::new();
    for unit in units {
        let sign = match *unit {
            MARK if hotkeys && !marked => Sign::Mark,
            SPACE if marked => Sign::Held,
            unit => Sign::Plain(unit),
        };
        marked = sign == Sign::Mark;
        found.push(sign);
    }
    found
}

/// 意味の決まった文字の滑らかさ (`TextRenderingHint` の 1 から 5)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Hint {
    /// SingleBitPerPixelGridFit。
    Solid,
    /// SingleBitPerPixel。
    Bare,
    /// AntiAliasGridFit。
    Fitted,
    /// AntiAlias。
    Fine,
    /// ClearTypeGridFit。
    Color,
}

impl Hint {
    /// 番号 `value` の滑らかさ。
    ///
    /// # 契約
    /// - 拒む: 既定 (0) と、無い番号は `None`
    /// - 後: 1 から 5 の順の滑らかさ @kani(gdiplus_text_hints)
    pub(super) const fn given(value: u32) -> Option<Hint> {
        match value {
            1 => Some(Hint::Solid),
            2 => Some(Hint::Bare),
            3 => Some(Hint::Fitted),
            4 => Some(Hint::Fine),
            5 => Some(Hint::Color),
            _ => None,
        }
    }

    /// 起動してから初めて置く文章の滑らかさが `first` のときの、既定 (0) の意味。
    ///
    /// Windows は、初めの文章が既定のときだけ画面の設定 (SPI_GETFONTSMOOTHING と SPI_GETFONTSMOOTHINGTYPE) を読む。
    ///
    /// # 契約
    /// - 後: 初めの文章が既定なら、画面の設定 (guest/spi.golden の 1 と 2) の ClearType。他は、設定によらず白黒 @kani(gdiplus_text_hints) @test(sake::guests gdipauto::the_default_host_matches_windows)
    pub(super) const fn system(first: Option<Hint>) -> Hint {
        match first {
            None => Hint::Color,
            Some(_) => Hint::Solid,
        }
    }
}
