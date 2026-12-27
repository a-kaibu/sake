//! 文字のレイアウト (IDWriteTextLayout) の状態: 文字列・大きさ・全体の形式と、位置の範囲ごとの書式。

use sake_save::Save;
use crate::format::Format;
use crate::real;
use crate::spans::Spans;

use super::measured::Measured;

/// 位置の範囲ごとの書式。
#[derive(Clone, Debug, PartialEq, Save)]
pub struct Style {
    /// 書体の集まり。NULL を据えたら 0。
    pub collection: u32,
    /// 書体の家族の名前。
    pub family: Vec<u16>,
    /// 地域の名前 (小文字)。
    pub locale: Vec<u16>,
    /// ゲストの描画の効果 (無ければ 0)。
    pub effect: u32,
    /// ゲストの行の中のオブジェクト (無ければ 0)。
    pub inline: u32,
    /// 太さ。
    pub weight: u32,
    /// 傾き。
    pub slant: u32,
    /// 幅。
    pub stretch: u32,
    /// 大きさ。
    pub size: f32,
    /// 下線 (BOOL)。
    pub underline: bool,
    /// 取り消し線 (BOOL)。
    pub strike: bool,
    /// 字の間隔: 前・後ろ・最小の送り。
    pub gaps: [f32; 3],
}

impl Style {
    /// 形式 `format` の書式。
    ///
    /// # 契約
    /// - 後: 形式の集まり・家族・地域・太さ・傾き・幅・大きさで、線と間隔の無い書式 @test(sake::guests dwrange::the_default_host_matches_windows)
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
#[derive(Clone, Copy, Debug, PartialEq, Save)]
pub struct Compatible {
    /// 一つの単位の画素の数。
    pub scale: f32,
    /// 変換の行列。
    pub matrix: [f32; 6],
    /// 自然な送り幅か。
    pub natural: bool,
}

/// 文字のレイアウト。
#[derive(Clone, Debug, PartialEq, Save)]
pub struct Layout {
    /// 工場。
    pub factory: u32,
    /// 文字列。
    pub text: Vec<u16>,
    /// 全体の形式。
    pub format: Format,
    /// 幅と高さ (単精度の語)。
    pub sides: [u32; 2],
    /// 範囲の書式を一度でも変えたか。変えるまで、範囲は形式の持つ参照を使う。
    pub parted: bool,
    /// 範囲ごとの書式。
    pub styles: Spans<Style>,
    /// GDI に合わせるなら、その求め方。
    pub compatible: Option<Compatible>,
    /// 行の中のオブジェクトと印の測った値。性質を変えたら `None`。
    pub measured: Option<Measured>,
    /// 測った値を持つ間の、オブジェクトと印の参照 (一つごと)。
    pub held: Vec<u32>,
}

impl Layout {
    /// 文字列 `text` の、形式 `format` のレイアウト。
    ///
    /// # 契約
    /// - 拒む: 幅か高さが負か NaN なら `None`
    /// - 後: 全体が形式の書式のレイアウト @test(sake::guests dwrange::the_default_host_matches_windows)
    #[must_use]
    pub fn new((factory, format): (u32, Format), text: Vec<u16>, sides: [u32; 2], compatible: Option<Compatible>) -> Option<Self> {
        let styles = Spans::new(Style::of(&format));
        sides.iter().all(|side| real::not_negative(*side)).then_some(Self { factory, text, format, sides, parted: false, styles, compatible, measured: None, held: Vec::new() })
    }
}
