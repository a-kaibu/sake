//! 色を採る途中の状態と、殻への頼み。

use sake_image::{Format, Size};
use sake_save::Save;
use sake_winapi::invoke::{Invoke, Returned};
use sake_winapi::step::Ask;

use crate::object::Object;

/// 呼び出しの引数。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Start {
    /// 中身を入れるパレット。
    pub this: u32,
    /// 源。
    pub source: u32,
    /// 色の数。
    pub count: u32,
    /// 透明な黒を含めるか。
    pub transparent: bool,
}

/// 写しの道。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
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

/// パレットを聞く所。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Colored {
    /// 二度目の形式の索引のパレット。
    Early,
    /// 三度目の形式の索引のパレット。
    Palette,
    /// そのまま通る道の、三度目の形式のパレット。
    Passed,
}

/// 源に聞いている間に持つもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Asking {
    /// 引数。
    pub start: Start,
    /// 写しの道。
    pub path: Path,
    /// 一度目の大きさ (写す大きさ)。聞く前は 0。
    pub size: Size,
    /// 二度目の大きさの幅 (一行ずつの写しの行の幅を数える)。
    pub wide: u32,
    /// 二度目の大きさの高さ。
    pub high: u32,
    /// 画素の形式 (最後に聞いた答え)。
    pub format: Format,
    /// 源に渡したパレットの物 (渡していなければ 0)。
    pub palette: u32,
    /// 二度目の形式が索引か (作るビットマップがパレットを持つか)。
    pub indexed: bool,
}

/// 写しの途中で持つもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Reading {
    /// 聞き終えたもの。
    pub asking: Asking,
    /// 画素を写すブロック。
    pub block: u32,
    /// ブロックの中の一行の間隔。
    pub step: u32,
    /// 次に写す行 (全体を一回で写す道では 0)。
    pub row: u32,
}

/// 殻への頼み。
#[derive(Debug)]
pub enum Wanted {
    /// ゲストの方法を呼ぶ。
    Call(Invoke),
    /// 物を作る。
    Object(Box<Object>),
    /// `bytes` バイトの 0 のブロックを取る。
    Block(u32),
    /// 読みの後始末: CMYK の道なら最後のエラーを変え、絵を選べたなら gdi32 と user32 を読み込み、パレットの物を離し、
    /// ブロックを返す。0 はそれぞれ何もしない。
    Finish {
        /// 離すパレットの物。
        palette: u32,
        /// 返すブロック。
        block: u32,
        /// CMYK の道の色を読んだか。
        inked: bool,
        /// パレットの中身を選んだか。
        loaded: bool,
    },
}

impl From<Invoke> for Wanted {
    fn from(invoke: Invoke) -> Self {
        Self::Call(invoke)
    }
}

/// [`Wanted`] の済み方。
#[derive(Debug)]
pub enum Supplied {
    /// ゲストの方法の戻り。
    Returned(Returned),
    /// 作った物のポインタ。
    Made(u32),
    /// 取ったブロック。取れなければ `None`。
    Block(Option<u32>),
    /// 後始末をした。
    Done,
}

impl Ask for Wanted {
    type Reply = Supplied;
}

/// 頼みが済んだ後の続き。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Next {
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
    /// CopyPalette に渡すパレットの物を作った。
    Made(Asking, Colored),
    /// 二度目の形式の索引のパレットを聞いた。
    Early(Asking),
    /// 一度目の大きさを聞いた。
    Size(Asking),
    /// 変換の元のインターフェイスを尋ねた。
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
    /// 全体を写すブロックを取った。
    Whole(Asking),
    /// 一行ずつ写すブロックを取った。
    Rows(
        Asking,
        /// ブロックの中の一行の間隔。
        u32,
    ),
    /// 全体か一行を写した。
    Copied(Reading),
    /// 後始末の後で、この答えを返す。
    Done(u32),
}

impl Next {
    /// 源に渡して持っているパレットの物。無ければ 0。
    ///
    /// # 契約
    /// - 後: どの続きも持つパレット @test(sake_windowscodecs_core::sampling::tests::a_refused_source_releases_the_palette)
    #[must_use]
    pub const fn palette(&self) -> u32 {
        match self {
            Self::First(_) | Self::Asked(..) | Self::Second(..) | Self::Done(_) => 0,
            Self::Made(asking, _)
            | Self::Early(asking)
            | Self::Size(asking)
            | Self::Converting(asking)
            | Self::Resized(asking)
            | Self::Third(asking)
            | Self::Palette(asking)
            | Self::Passed(asking)
            | Self::Fourth(asking)
            | Self::Again(asking)
            | Self::Resolution(asking)
            | Self::Whole(asking)
            | Self::Rows(asking, _) => asking.palette,
            Self::Copied(reading) => reading.asking.palette,
        }
    }
}
