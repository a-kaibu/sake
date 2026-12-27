//! 色を採る途中の状態。

use super::*;

/// 呼び出しの引数。
#[derive(Clone, Copy, Debug, Save)]
pub struct Start {
    /// 中身を入れるパレット。
    #[save(1)]
    pub(crate) this: u32,
    /// 源。
    #[save(2)]
    pub(crate) source: u32,
    /// 色の数。
    #[save(3)]
    pub(crate) count: u32,
    /// 透明な黒を含めるか。
    #[save(4)]
    pub(crate) transparent: bool,
    /// 形式の変換器の初期化のための読みなら、読み終えた後で続けるもの。
    #[save(5, absent = None)]
    pub(crate) converting: Option<convert::Resume>,
}

/// 写しの道。
#[derive(Clone, Copy, Debug, Save)]
pub enum Path {
    /// 一度目の形式が 24bppBGR。
    #[save(1)]
    Direct,
    /// 二度目の形式が 24bppBGR。
    #[save(2)]
    Through,
    /// 二度目の形式が CMYK。
    #[save(3)]
    Inked,
    /// 他。
    #[save(4)]
    Converted,
}

/// 源に聞いている間に持つもの。
#[derive(Clone, Copy, Debug, Save)]
pub struct Asking {
    /// 引数。
    #[save(1)]
    pub(super) start: Start,
    /// 写しの道。
    #[save(2)]
    pub(super) path: Path,
    /// 一度目の大きさ (写す大きさ)。聞く前は 0。
    #[save(3)]
    pub(super) size: Size,
    /// 二度目の大きさの幅 (一行ずつの写しの行の幅を数える)。
    #[save(4)]
    pub(super) wide: u32,
    /// 二度目の大きさの高さ。
    #[save(5)]
    pub(super) high: u32,
    /// 画素の形式 (最後に聞いた答え)。
    #[save(6)]
    pub(super) format: Format,
    /// 源に渡したパレットの物 (渡していなければ 0)。
    #[save(7)]
    pub(super) palette: u32,
    /// 二度目の形式が索引か (作るビットマップがパレットを持つか)。
    #[save(8)]
    pub(super) indexed: bool,
}

/// 写しの途中で持つもの。
#[derive(Clone, Copy, Debug, Save)]
pub struct Reading {
    /// 聞き終えたもの。
    #[save(1)]
    pub(super) asking: Asking,
    /// 画素を写すブロック。
    #[save(2)]
    pub(super) block: u32,
    /// ブロックの中の一行の間隔。
    #[save(3)]
    pub(super) step: u32,
    /// 次に写す行 (全体を一回で写す道では 0)。
    #[save(4)]
    pub(super) row: u32,
}

/// 源を呼んだ後の続き。
#[derive(Clone, Copy, Debug, Save)]
pub enum Step {
    /// 一度目の形式を聞いた。
    #[save(1)]
    First(#[save(1)] Start),
    /// 道を決める前にインターフェイスを尋ねた。
    #[save(2)]
    Asked(
        #[save(1)] Start,
        /// 一度目の形式が 24bppBGR か。
        #[save(2)]
        bool,
    ),
    /// 二度目の形式を聞いた。
    #[save(3)]
    Second(
        #[save(1)] Start,
        /// 一度目の形式が 24bppBGR か。
        #[save(2)]
        bool,
    ),
    /// 二度目の形式の索引のパレットを聞いた。
    #[save(4)]
    Early(#[save(1)] Asking),
    /// 一度目の大きさを聞いた。
    #[save(5)]
    Size(#[save(1)] Asking),
    /// [`IID_CONVERTING`] を尋ねた。
    #[save(6)]
    Converting(#[save(1)] Asking),
    /// 二度目の大きさを聞いた (24bppBGR の道では三度目の形式の前)。
    #[save(7)]
    Resized(#[save(1)] Asking),
    /// 三度目の形式を聞いた。
    #[save(8)]
    Third(#[save(1)] Asking),
    /// 三度目の形式の索引のパレットを、大きさか解像度の後で聞いた。
    #[save(9)]
    Palette(#[save(1)] Asking),
    /// そのまま通る道の、三度目の形式のパレットを聞いた。
    #[save(10)]
    Passed(#[save(1)] Asking),
    /// そのまま通る道の四度目の形式を聞いた。
    #[save(11)]
    Fourth(#[save(1)] Asking),
    /// CMYK の道で、もう一度インターフェイスを尋ねた。
    #[save(12)]
    Again(#[save(1)] Asking),
    /// 解像度を聞いた。
    #[save(13)]
    Resolution(#[save(1)] Asking),
    /// 全体か一行を写した。
    #[save(14)]
    Copied(#[save(1)] Reading),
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
