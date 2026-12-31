//! [`super::LockBitmap`] の殻への頼みと、その後の続き。

use sake_image::{Format, Rect, Size};
use sake_save::Save;
use sake_winapi::portable::WordOut;
use sake_winapi::guest::Va;
use sake_winapi::invoke::{Invoke, Returned};
use sake_winapi::step::Ask;

use crate::bitmap::Held;
use crate::object::Object;

/// 殻への頼み。
#[derive(Debug)]
pub enum Wanted {
    /// ゲストの作った源 `source` の全体を写してから据え付ける。呼び出しの答えは殻が決める。
    Fill {
        /// ビットマップ。
        this: u32,
        /// 源。
        source: u32,
        /// 矩形。
        rect: u32,
        /// 読み書きの旗。
        flags: u32,
        /// 出力先。
        out: WordOut,
    },
    /// 遅れて写すビットマップ `this` の画素を今写す。源が断れば、その答えで呼び出しを終える。
    Load {
        /// ビットマップ。
        this: u32,
    },
    /// 画素を初めて使うときの覚え書きを読み込む。
    Notice,
    /// 形式 `format` で大きさ `size` の 0 の画素のブロックを作る。
    Placed {
        /// 画素の形式。
        format: Format,
        /// 大きさ。
        size: Size,
    },
    /// ビットマップ `this` の矩形の画素を新しいブロックに写す。
    Copy {
        /// ビットマップ。
        this: u32,
        /// 矩形。
        rect: Rect,
    },
    /// ゲストの関数を呼ぶ。
    Call(Invoke),
    /// 使わなかったブロックを返す。
    Return {
        /// ブロックの先頭。
        at: u32,
    },
    /// 参照 1 の物を作る。
    Object(Box<Object>),
}

/// [`Wanted`] の済み方。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Supplied {
    /// 済んだ。
    Done,
    /// 作ったブロック。
    Block(Held),
    /// ゲストの関数の戻り。
    Returned(Returned),
    /// 作った物のポインタ。
    Made(u32),
}

impl Ask for Wanted {
    type Reply = Supplied;
}

/// 確かめ終えた据え付けの頼み。
#[derive(Clone, Copy, Debug, Save)]
pub struct Request {
    /// ビットマップ。
    pub(super) this: u32,
    /// 読み書きの旗。
    pub(super) flags: u32,
    /// 据え付ける矩形。
    pub(super) rect: Rect,
    /// 出力先。
    pub(super) out: WordOut,
}

/// 頼みが済んだ後の続き。
#[derive(Clone, Copy, Debug, Save)]
pub enum Next {
    /// 源を写し終えた。
    Filled,
    /// 画素を写し終えた。
    Loaded(Request),
    /// 覚え書きを読み込んだ。
    Noticed(Request),
    /// 別のブロックに画素を写した。
    Copied(Request),
    /// 源を毎回読むビットマップのブロックを作った。
    Placed {
        /// 据え付けの頼み。
        request: Request,
        /// 呼び出しの矩形のポインタ。
        rect: Va,
        /// 源。
        source: u32,
    },
    /// 源の CopyPixels から戻った。
    Called {
        /// 据え付けの頼み。
        request: Request,
        /// 写したブロック。
        block: Held,
    },
    /// ブロックを返し終えた。
    Refused(u32),
    /// 据え付けの物を作った。
    Made(WordOut),
}
