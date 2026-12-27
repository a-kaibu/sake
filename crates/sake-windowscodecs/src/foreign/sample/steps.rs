//! 色を採る途中の状態。

use super::*;

/// 呼び出しの引数。
#[derive(Clone, Copy, Debug, Save)]
pub struct Start {
    /// 中身を入れるパレット。
    pub(crate) this: u32,
    /// 源。
    pub(crate) source: u32,
    /// 色の数。
    pub(crate) count: u32,
    /// 透明な黒を含めるか。
    pub(crate) transparent: bool,
    /// 形式の変換器の初期化のための読みなら、読み終えた後で続けるもの。
    pub(crate) converting: Option<convert::Resume>,
}

/// 写しの道。
#[derive(Clone, Copy, Debug, Save)]
pub enum Path {
    /// 一度目の形式が 24bppBGR。
    Direct,
    /// 二度目の形式が 24bppBGR。
    Through,
    /// 二度目の形式が CMYK。
    Inked,
    /// 他。
    Converted,
}

/// 源に聞いている間に持つもの。
#[derive(Clone, Copy, Debug, Save)]
pub struct Asking {
    /// 引数。
    pub(super) start: Start,
    /// 写しの道。
    pub(super) path: Path,
    /// 一度目の大きさ (写す大きさ)。聞く前は 0。
    pub(super) size: Size,
    /// 二度目の大きさの幅 (一行ずつの写しの行の幅を数える)。
    pub(super) wide: u32,
    /// 二度目の大きさの高さ。
    pub(super) high: u32,
    /// 画素の形式 (最後に聞いた答え)。
    pub(super) format: Format,
    /// 源に渡したパレットの物 (渡していなければ 0)。
    pub(super) palette: u32,
    /// 二度目の形式が索引か (作るビットマップがパレットを持つか)。
    pub(super) indexed: bool,
}

/// 写しの途中で持つもの。
#[derive(Clone, Copy, Debug, Save)]
pub struct Reading {
    /// 聞き終えたもの。
    pub(super) asking: Asking,
    /// 画素を写すブロック。
    pub(super) block: u32,
    /// ブロックの中の一行の間隔。
    pub(super) step: u32,
    /// 次に写す行 (全体を一回で写す道では 0)。
    pub(super) row: u32,
}

/// 源を呼んだ後の続き。
#[derive(Clone, Copy, Debug, Save)]
pub enum Step {
    /// 一度目の形式を聞いた。
    First(Start),
    /// 道を決める前にインターフェイスを尋ねた。
    Asked(
        Start,
        /// 一度目の形式が 24bppBGR か。
        bool,
    ),
    /// 二度目の形式を聞いた。
    Second(
        Start,
        /// 一度目の形式が 24bppBGR か。
        bool,
    ),
    /// 二度目の形式の索引のパレットを聞いた。
    Early(Asking),
    /// 一度目の大きさを聞いた。
    Size(Asking),
    /// [`IID_CONVERTING`] を尋ねた。
    Converting(Asking),
    /// 二度目の大きさを聞いた (24bppBGR の道では三度目の形式の前)。
    Resized(Asking),
    /// 三度目の形式を聞いた。
    Third(Asking),
    /// 三度目の形式の索引のパレットを、大きさか解像度の後で聞いた。
    Palette(Asking),
    /// そのまま通る道の、三度目の形式のパレットを聞いた。
    Passed(Asking),
    /// そのまま通る道の四度目の形式を聞いた。
    Fourth(Asking),
    /// CMYK の道で、もう一度インターフェイスを尋ねた。
    Again(Asking),
    /// 解像度を聞いた。
    Resolution(Asking),
    /// 全体か一行を写した。
    Copied(Reading),
}

impl Step {
    /// 呼び出しの引数。
    ///
    /// # 契約
    /// - 後: どの続きも持つ引数 @test(sake::guests wicguestcut::the_default_host_matches_windows)
    pub(super) const fn start(&self) -> Start {
        match self {
            Step::First(start) | Step::Asked(start, _) | Step::Second(start, _) => *start,
            Step::Early(asking) | Step::Size(asking) | Step::Converting(asking) | Step::Resized(asking) | Step::Third(asking) | Step::Palette(asking) | Step::Passed(asking) | Step::Fourth(asking) | Step::Again(asking) | Step::Resolution(asking) => asking.start,
            Step::Copied(reading) => reading.asking.start,
        }
    }
}
