//! [`super`] の方法の殻への頼みと、その後の続き。

use sake_image::{Palette, Rect};
use sake_save::Save;
use sake_winapi::portable::WordOut;
use sake_winapi::step::Ask;

use crate::bitmap::Bitmap;
use crate::object::Object;

/// ゲストの作った源からの作り方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    /// CreateBitmapFromSource の作り方 (3 以上は源に聞いた後で断る)。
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
}

/// 殻への頼み。
#[derive(Debug)]
pub enum Wanted {
    /// ゲストの作った源 `under` に聞きながらビットマップを作る。呼び出しの答えは殻が決める。
    Guest {
        /// 源。
        under: u32,
        /// 出力先。
        out: WordOut,
        /// 作り方。
        part: Part,
    },
    /// 源 `under` の矩形を写した新しいビットマップ (まだ物にしていない)。
    Copy {
        /// 源。
        under: u32,
        /// 矩形。
        rect: Rect,
    },
    /// 源 `under` から引き継ぐパレット。
    Carried {
        /// 源。
        under: u32,
    },
    /// 参照 1 の物を作る。
    Object(Box<Object>),
    /// 流れを読んでデコーダーを作る。呼び出しの答えは殻が決める。
    Stream {
        /// 流れ。
        stream: u32,
        /// 出力先。
        out: WordOut,
        /// 作るときに全て読むか。
        on_load: bool,
    },
    /// ファイルを開いて読み、デコーダーを作る。呼び出しの答えは殻が決める。
    Open {
        /// 名前の番地。
        name: u32,
        /// 読み書きの指定。
        access: u32,
        /// 出力先。
        out: WordOut,
        /// 作るときに全て読むか。
        on_load: bool,
    },
}

/// [`Wanted`] の済み方。
#[derive(Debug)]
pub enum Supplied {
    /// 写したビットマップ。
    Copied(Box<Bitmap>),
    /// 引き継ぐパレット。
    Carried(Option<Palette>),
    /// 作った物のポインタ。
    Made(u32),
}

impl Ask for Wanted {
    type Reply = Supplied;
}

/// 頼みが済んだ後の続き。
#[derive(Clone, Copy, Debug, Save)]
pub enum Next {
    /// 答えは殻が決める。
    Forwarded,
    /// 写したビットマップを物にする。
    Copied(WordOut),
    /// 源を毎回読むビットマップを作る。
    Viewed {
        /// 源。
        under: u32,
        /// 出力先。
        out: WordOut,
    },
    /// 物を作った。
    Made(WordOut),
}
