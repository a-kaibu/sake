//! 初期化の途中の状態と、殻への頼み。

use sake_image::{Format, Palette, Size};
use sake_save::Save;
use sake_winapi::guest::Va;
use sake_winapi::invoke::{Invoke, Returned};
use sake_winapi::step::Ask;

use super::Asked;
use crate::object::Object;
use crate::sampling;

/// 初期化の引数。
#[derive(Clone, Copy, Debug, PartialEq, Save)]
pub struct Init {
    /// 変換器。
    pub this: u32,
    /// 源。
    pub source: u32,
    /// 頼まれた形式の GUID の番地。
    pub format: Va,
    /// 他の引数。
    pub asked: Asked,
    /// 源の色から選ぶパレットを入れる物 (源の色を読まなければ 0)。
    pub chosen: u32,
}

/// 源の色を読み終えた後で、変換器の初期化を続けるもの。
#[derive(Clone, Copy, Debug, PartialEq, Save)]
pub struct Resume {
    /// 引数。
    pub init: Init,
    /// 大きさ。
    pub size: Size,
    /// 始めの形式。
    pub first: Format,
    /// 頼まれた形式。
    pub to: Format,
    /// 透明な黒を足すか。
    pub clear: bool,
}

/// 変換を決めた後で、もう一度聞くもの。
#[derive(Clone, Copy, Debug, PartialEq, Save)]
pub struct Plan {
    /// 引数。
    pub init: Init,
    /// 頼まれた形式。
    pub to: Format,
}

/// 殻への頼み。
#[derive(Debug)]
pub enum Wanted {
    /// ゲストの方法を呼ぶ。
    Call(Invoke),
    /// 物を作る。
    Object(Box<Object>),
    /// 番地の GUID の形式を引く。
    Format(Va),
    /// 最後のエラーを、CMYK を扱うときの値にする。
    Inked,
    /// 源の色を読んで、パレット `start.this` を選ぶ。`size` があれば CMYK の源を聞き終えた所から読む。
    Sample {
        /// 色を採る引数。
        start: sampling::Start,
        /// CMYK の源の大きさ。
        size: Option<Size>,
    },
    /// 物の参照を一つ減らし、最後なら消す。
    Drop(u32),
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
    /// 引いた形式。`Err` は断りの HRESULT。
    Format(Result<Format, u32>),
    /// 源の色を読んだ答え (HRESULT)。
    Colors(u32),
    /// した。
    Done,
}

impl Ask for Wanted {
    type Reply = Supplied;
}

/// 頼みが済んだ後の続き。
#[derive(Clone, Debug, PartialEq, Save)]
pub enum Next {
    /// IWICBitmapSourceTransform を尋ねた。
    Transform(Init),
    /// 始めの形式を聞いた。
    First(Init),
    /// 始めの大きさを聞いた。
    Size(
        Init,
        /// 始めの形式。
        Format,
    ),
    /// 頼まれた形式を引いた。
    Target(Init, Size, Format),
    /// 変換の元のインターフェイスを尋ねた。
    Bitmap(
        Init,
        /// 始めの形式。
        Format,
        /// 頼まれた形式。
        Format,
    ),
    /// 変換の元を聞くために最後のエラーを変えた。
    Inking(Plan),
    /// 変換の元の形式を聞いた。
    Again(Plan),
    /// 変換の元の大きさを聞いた。
    Sized(
        Plan,
        /// 変換の元の形式。
        Format,
    ),
    /// 索引の源のためのパレットの物を作った。
    Source(Plan, Format, Size),
    /// 索引の源のパレットを聞いた。
    Palette {
        /// 変換。
        plan: Plan,
        /// 変換の元の形式。
        from: Format,
        /// 大きさ。
        size: Size,
        /// 源に渡したパレットの物。
        palette: u32,
    },
    /// 索引の源のパレットを離した。
    Colored {
        /// 変換。
        plan: Plan,
        /// 変換の元の形式。
        from: Format,
        /// 大きさ。
        size: Size,
        /// 読んだ色。
        colors: Result<Palette, u32>,
    },
    /// 透明な色を含むパレットを選ぶ前に、形式を聞いた。
    Clear(
        Init,
        /// 始めの形式。
        Format,
        /// 頼まれた形式。
        Format,
    ),
    /// CMYK の源の形式を聞いた。
    Inked(
        Init,
        /// 頼まれた形式。
        Format,
    ),
    /// CMYK の源の大きさを聞いた。
    Measured(
        Init,
        /// 聞き直した形式。
        Format,
        /// 頼まれた形式。
        Format,
    ),
    /// CMYK の源に IWICBitmapSourceTransform を尋ねた。
    Turned(Resume),
    /// 源の色からパレットを選ぶ物を作った。
    Choosing(Resume),
    /// 源の色を読んだ。
    Colors(Resume),
    /// CMYK の源の準備の後のディザのために、最後のエラーを変えた。
    Ready(Resume),
    /// 物を離した後で、源の参照を `left` 個足して `code` を返す。
    Holding {
        /// 源。
        source: u32,
        /// 残りの数。
        left: usize,
        /// 答え。
        code: u32,
    },
}
