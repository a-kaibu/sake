//! 文字のレイアウト (IDWriteTextLayout) の状態: 文字列・大きさ・全体の形式と、位置の範囲ごとの書式。

use super::super::format::Format;
use super::super::real;
use super::spans::Spans;

/// 位置の範囲ごとの書式。
#[derive(Clone, Debug, PartialEq)]
pub(in crate::win::dwrite) struct Style {
    /// 書体の集まり。NULL を据えたら 0。
    pub(in crate::win::dwrite) collection: u32,
    /// 書体の家族の名前。
    pub(in crate::win::dwrite) family: Vec<u16>,
    /// 地域の名前 (小文字)。
    pub(in crate::win::dwrite) locale: Vec<u16>,
    /// ゲストの描画の効果 (無ければ 0)。
    pub(in crate::win::dwrite) effect: u32,
    /// ゲストの行の中のオブジェクト (無ければ 0)。
    pub(in crate::win::dwrite) inline: u32,
    /// 太さ。
    pub(in crate::win::dwrite) weight: u32,
    /// 傾き。
    pub(in crate::win::dwrite) slant: u32,
    /// 幅。
    pub(in crate::win::dwrite) stretch: u32,
    /// 大きさ。
    pub(in crate::win::dwrite) size: f32,
    /// 下線 (BOOL)。
    pub(in crate::win::dwrite) underline: bool,
    /// 取り消し線 (BOOL)。
    pub(in crate::win::dwrite) strike: bool,
    /// 字の間隔: 前・後ろ・最小の送り。
    pub(in crate::win::dwrite) gaps: [f32; 3],
}

impl Style {
    /// 形式 `format` の書式。
    ///
    /// # 契約
    /// - 後: 形式の集まり・家族・地域・太さ・傾き・幅・大きさで、線と間隔の無い書式 @test(sake::guests dwrange::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&Format) -> Self)]
    fn of(format: &Format) -> Self {
        Self {
            collection: format.collection,
            family: format.family.clone(),
            locale: format.locale.clone(),
            effect: 0,
            inline: 0,
            weight: format.design.weight,
            slant: format.design.style,
            stretch: format.design.stretch,
            size: f32::from_bits(format.design.size),
            underline: false,
            strike: false,
            gaps: [0.0; 3],
        }
    }
}

/// GDI に合わせるレイアウトの求め方。
#[derive(Clone, Copy, Debug, PartialEq)]
pub(in crate::win::dwrite) struct Compatible {
    /// 一つの単位の画素の数。
    pub(in crate::win::dwrite) scale: f32,
    /// 変換の行列。
    pub(in crate::win::dwrite) matrix: [f32; 6],
    /// 自然な送り幅か。
    pub(in crate::win::dwrite) natural: bool,
}

/// 文字のレイアウト。
#[derive(Clone, Debug, PartialEq)]
pub(in crate::win::dwrite) struct Layout {
    /// 工場。
    pub(in crate::win::dwrite) factory: u32,
    /// 文字列。
    pub(in crate::win::dwrite) text: Vec<u16>,
    /// 全体の形式。
    pub(in crate::win::dwrite) format: Format,
    /// 幅と高さ (単精度の語)。
    pub(in crate::win::dwrite) sides: [u32; 2],
    /// 範囲の書式を一度でも変えたか。変えるまで、範囲は形式の持つ参照を使う。
    pub(in crate::win::dwrite) parted: bool,
    /// 範囲ごとの書式。
    pub(in crate::win::dwrite) styles: Spans<Style>,
    /// GDI に合わせるなら、その求め方。
    pub(in crate::win::dwrite) compatible: Option<Compatible>,
}

impl Layout {
    /// 文字列 `text` の、形式 `format` のレイアウト。
    ///
    /// # 契約
    /// - 拒む: 幅か高さが負か NaN なら `None`
    /// - 後: 全体が形式の書式のレイアウト @test(sake::guests dwrange::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: ゲストの値はどの値でも (範囲を確かめるだけ)
    #[flux_rs::spec(fn((u32, Format), Vec<u16>, [u32; 2], Option<Compatible>) -> Option<Self>)]
    pub(in crate::win::dwrite) fn new((factory, format): (u32, Format), text: Vec<u16>, sides: [u32; 2], compatible: Option<Compatible>) -> Option<Self> {
        let styles = Spans::new(Style::of(&format));
        sides.iter().all(|side| real::not_negative(*side)).then_some(Self { factory, text, format, sides, parted: false, styles, compatible })
    }
}
