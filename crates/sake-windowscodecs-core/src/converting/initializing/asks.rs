//! [`super`] の方法の殻への頼みと、その後の続き。

use sake_save::Save;
use sake_winapi::portable::WordOut;
use sake_winapi::guest::Va;
use sake_winapi::step::Ask;

use crate::converting::Ready;
use crate::object::Object;

/// Initialize の、形式の他の引数。
#[derive(Clone, Copy, Debug, PartialEq, Save)]
pub struct Asked {
    /// WICBitmapDitherType。
    pub dither: u32,
    /// パレットの物 (NULL なら 0)。
    pub palette: u32,
    /// 透明度のしきい値。
    pub threshold: f64,
    /// WICBitmapPaletteType。
    pub kind: u32,
}

/// WIC の物の源からの初期化。
#[derive(Clone, Copy, Debug, Save)]
pub struct Start {
    /// 変換器。
    pub this: u32,
    /// 源。
    pub under: u32,
    /// 形式の番地。
    pub format: Va,
    /// 他の引数。
    pub asked: Asked,
    /// WICConvertBitmapSource の出力先。
    pub out: Option<WordOut>,
}

/// 殻への頼み。
#[derive(Debug)]
pub enum Wanted {
    /// ゲストの作った源に聞きながら初期化する。呼び出しの答えは殻が決める。
    Guest {
        /// 変換器。
        this: u32,
        /// 源。
        under: u32,
        /// 形式の番地。
        format: Va,
        /// 他の引数。
        asked: Asked,
    },
    /// WICCreateImagingFactory_Proxy が工場を作った後なら、最後のエラーを 0 にする。
    Greet,
    /// 参照 1 の物を作る。
    Object(Box<Object>),
    /// WIC の物の源から形式への変換を用意する。
    Prepare {
        /// 源。
        under: u32,
        /// 形式の番地。
        format: Va,
        /// 他の引数。
        asked: Asked,
        /// 透明にするアルファの値。
        clear: u8,
    },
    /// 物の参照を一つ減らし、最後なら消す。
    Drop(u32),
}

/// [`Wanted`] の済み方。
#[derive(Debug)]
pub enum Supplied {
    /// した。
    Done,
    /// 作った物のポインタ。
    Made(u32),
    /// 用意した変換。`Err` は断りの HRESULT。
    Prepared(Result<Box<Ready>, u32>),
}

impl Ask for Wanted {
    type Reply = Supplied;
}

/// 頼みが済んだ後の続き。
#[derive(Clone, Copy, Debug, Save)]
pub enum Next {
    /// 答えは殻が決める。
    Forwarded,
    /// 最後のエラーを扱った。
    Greeted {
        /// 源。
        under: u32,
        /// 形式の番地。
        format: Va,
        /// 出力先。
        out: WordOut,
    },
    /// 変換器を作った。
    Made {
        /// 源。
        under: u32,
        /// 形式の番地。
        format: Va,
        /// 出力先。
        out: WordOut,
    },
    /// 変換を用意した。
    Prepared(Start),
    /// 失敗した変換器を消した。
    Dropped(u32),
}
