//! 作る途中の状態。

use super::*;

/// 作り方。
#[derive(Clone, Copy, Debug, Save)]
pub enum Part {
    /// CreateBitmapFromSource の 2 以上の作り方 (3 以上は聞いた後で断る)。
    Whole(u32),
    /// CreateBitmapFromSourceRect の矩形の引数。
    Cut {
        /// 左。
        x: u32,
        /// 上。
        y: u32,
        /// 幅。
        width: u32,
        /// 高さ。
        height: u32,
    },
    /// 写していないビットマップの、全体の写し。
    Fill(Fill),
}

/// 呼び出しの引数。
#[derive(Clone, Copy, Debug, Save)]
pub struct Start {
    /// 源。
    pub(super) source: u32,
    /// 出力先。
    pub(super) out: u32,
    /// 作り方。
    pub(super) part: Part,
}

impl Start {
    /// 写していないビットマップ `fill.this` のための、源 `source` の全体の写しの引数。
    ///
    /// # 契約
    /// - 後: 出力先の無い全体の写し @test(sake::guests wiclazy::the_default_host_matches_windows)
    #[must_use]
    pub(crate) const fn filling(source: u32, fill: Fill) -> Start {
        Start { source, out: 0, part: Part::Fill(fill) }
    }
}

/// 一度目の大きさを聞いた後で決まったもの。
#[derive(Clone, Copy, Debug, Save)]
pub struct Chosen {
    /// 引数。
    pub(super) start: Start,
    /// 写す矩形。終わりが 0x7fffffff を超える矩形は `None` で、二度目の形式を聞いた後で断る。
    pub(super) rect: Option<Rect>,
}

/// 写しの前に聞き終えたもの。
#[derive(Clone, Copy, Debug, Save)]
pub struct Copying {
    /// 源。
    pub(super) source: u32,
    /// 出力先。
    pub(super) out: u32,
    /// 写す矩形。
    pub(super) rect: Rect,
    /// 画素の形式。
    pub(super) format: Format,
    /// 解像度。
    pub(super) resolution: [u32; 4],
    /// 源に渡したパレットの物 (索引の形式でなければ 0)。
    pub(super) palette: u32,
    /// 写していないビットマップのための写しなら、その後で行うこと。
    pub(super) fill: Option<Fill>,
    /// 源を毎回読むビットマップを作る (画素は写さない)。
    pub(super) view: bool,
}

/// 源を呼んだ後の続き。
#[derive(Clone, Copy, Debug, Save)]
pub enum Step {
    /// 一度目の形式を聞いた。
    Format(Start),
    /// 変換の元のインターフェイスを尋ねた。
    Query(Start),
    /// 一度目の大きさを聞いた。
    Size(Start),
    /// 矩形の二度目の大きさを聞いた。
    Resized(Chosen),
    /// 二度目の形式を聞いた。
    Again(Chosen),
    /// 解像度を聞いた。
    Resolution(
        Chosen,
        /// 画素の形式。
        Format,
    ),
    /// パレットを聞いた。
    Palette(Copying),
    /// 画素を写した。
    Pixels(
        Copying,
        /// ビットマップのブロック。
        Held,
    ),
    /// 写した後で源を離した。
    Released(Fill),
}
