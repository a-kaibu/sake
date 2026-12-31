//! ビットマップを作る途中の状態と、殻への頼み。

use sake_image::{Format, Palette, Rect, Size};
use sake_save::Save;
use sake_winapi::portable::WordOut;
use sake_winapi::invoke::{Invoke, Returned};
use sake_winapi::step::Ask;

use crate::bitmap::Held;
use crate::bitmap::calls::Change;
use crate::object::Object;

/// 写した後に行う方法と、その引数。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Use {
    /// CopyPixels。
    Pixels {
        /// 矩形。
        rect: u32,
        /// 行の幅。
        stride: u32,
        /// 置き場のバイト数。
        size: u32,
        /// 置き場。
        out: u32,
    },
    /// Lock。
    Lock {
        /// 矩形。
        rect: u32,
        /// 読み書きの旗。
        flags: u32,
        /// 出力先。
        out: WordOut,
    },
    /// CopyPalette。
    Palette(u32),
    /// SetPalette と SetResolution。
    Change(Change),
}

/// 写しを終えた後に行うこと。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Fill {
    /// ビットマップ。
    pub this: u32,
    /// 行う方法。
    pub then: Use,
}

/// 作り方。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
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
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Start {
    /// 源。
    pub source: u32,
    /// 出力先 (写していないビットマップを写すときは 0)。
    pub out: WordOut,
    /// 作り方。
    pub part: Part,
}

/// 一度目の大きさを聞いた後で決まったもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Chosen {
    /// 引数。
    pub start: Start,
    /// 写す矩形。終わりが 0x7fffffff を超える矩形は `None` で、二度目の形式を聞いた後で断る。
    pub rect: Option<Rect>,
}

/// 写しの前に聞き終えたもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Copying {
    /// 源。
    pub source: u32,
    /// 出力先。
    pub out: WordOut,
    /// 写す矩形。
    pub rect: Rect,
    /// 画素の形式。
    pub format: Format,
    /// 解像度 (double の小さい桁の語から)。
    pub resolution: [u32; 4],
    /// 源に渡したパレットの物 (索引の形式でなければ 0)。
    pub palette: u32,
    /// 写していないビットマップを写すか。
    pub fill: Option<Fill>,
    /// 源を毎回読むビットマップを作るか。
    pub view: bool,
}

/// 殻への頼み。
#[derive(Debug)]
pub enum Wanted {
    /// ゲストの方法を呼ぶ。
    Call(Invoke),
    /// 大きさ `size` の 0 の画素のブロックを取る。
    Placed {
        /// 画素の形式。
        format: Format,
        /// 大きさ。
        size: Size,
    },
    /// パレットの物を離し (0 は何もしない)、物を作る。
    Object {
        /// 離すパレットの物。
        drop: u32,
        /// 作る物。
        object: Box<Object>,
    },
    /// パレットの物を離し、ブロックを返す。0 はそれぞれ何もしない。
    Release {
        /// 離すパレットの物。
        palette: u32,
        /// 返すブロック。
        block: u32,
    },
    /// 写し終えたビットマップで、方法を行う。続きは無い。
    Use(Fill),
}

/// [`Wanted`] の済み方。
#[derive(Debug)]
pub enum Supplied {
    /// ゲストの方法の戻り。
    Returned(Returned),
    /// 取ったブロック。取れない訳の HRESULT。
    Placed(Result<Held, u32>),
    /// 作った物のポインタ。
    Made(u32),
    /// 離した。
    Done,
}

impl From<Invoke> for Wanted {
    fn from(invoke: Invoke) -> Self {
        Self::Call(invoke)
    }
}

impl Ask for Wanted {
    type Reply = Supplied;
}

/// 頼みが済んだ後の続き。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Next {
    /// 始めの形式を聞いた。
    Format(Start),
    /// 変換の元のインターフェイスを尋ねた。
    Query(Start),
    /// 一度目の大きさを聞いた。
    Size(Start),
    /// 二度目の大きさを聞いた。
    Resized(Chosen),
    /// 二度目の形式を聞いた。
    Again(Chosen),
    /// 解像度を聞いた。
    Resolution(Chosen, Format),
    /// パレットの物を作った。
    Palette(Copying),
    /// パレットを聞いた。
    Colors(Copying),
    /// ブロックを取った。
    Placed(Copying),
    /// 画素を写した。
    Pixels(Copying, Held),
    /// 毎回読むビットマップ、遅れて写すビットマップ、写したビットマップを作った。
    Made {
        /// 源の参照を足すか。
        add_ref: Option<u32>,
        /// 出力先。
        out: WordOut,
    },
    /// ブロックとパレットを離した後で、源の失敗を返す。
    Failed(u32),
    /// パレットを離した後で、写し終えたビットマップを使う。
    Filled {
        /// 写し。
        copying: Copying,
        /// ブロック。
        held: Held,
        /// パレット。
        colors: Option<Palette>,
    },
    /// 写した後で源を離した。
    Released(Fill),
    /// ブロックを返した後で、写し終えたビットマップを使う。
    Discarded(Fill),
    /// 続きの無い頼みが済んだ。
    Ended,
}
