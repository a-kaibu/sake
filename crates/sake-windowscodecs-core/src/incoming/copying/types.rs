//! 写しの頼みと状態。

use sake_winapi::portable::WordOut;
use sake_image::{Rect, Size};
use sake_save::Save;
use sake_winapi::word::Word;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::invoke::{Invoke, Returned};
use sake_winapi::step::Ask;

use super::pulled::Pull;
use crate::incoming::asking::Waiting;
use crate::incoming::lines::Lines;
use crate::source::Objects;

/// GIF のデコーダーに尋ねていること。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Goal {
    /// 絵の数 (IWICBitmapDecoder::GetFrameCount)。
    Count,
    /// この番号の絵 (IWICBitmapDecoder::GetFrame)。
    Frame(u32),
}

/// デコーダーに尋ねる呼び出し。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Look {
    /// デコーダー。
    pub this: u32,
    /// 尋ねること。
    pub goal: Goal,
    /// 出力先。
    pub out: WordOut,
}

/// 流れを呼んでいる途中の写し。
#[derive(Clone, Debug, Save)]
pub struct Copying {
    /// 絵。
    pub(super) this: u32,
    /// 流れ。
    pub(super) stream: u32,
    /// 写す矩形。
    pub(super) rect: Rect,
    /// 置き場の行の幅。
    pub(super) stride: u32,
    /// 置き場。
    pub(super) out: Va,
    /// 待っている答えの形。
    pub(super) waiting: Waiting,
    /// BMP の行を読む途中。
    pub(super) lines: Option<Lines>,
    /// 上に重ねた大きさの変換か向きの変換の写しなら、集めている源の行。`this` は源の絵。
    pub(super) pull: Option<Pull>,
    /// 画素を写すのでなく、GIF の絵の数か後ろの絵を尋ねているなら、その中身。
    pub(super) goal: Option<(Goal, WordOut)>,
}

impl Copying {
    /// 流れを呼ぶ前の、何も写さない状態。
    pub(super) const fn at(this: u32, stream: u32, out: Va) -> Self {
        let rect = Rect { x: 0, y: 0, size: Size { width: 0, height: 0 } };
        Self { this, stream, rect, stride: 0, out, waiting: Waiting::Plain, lines: None, pull: None, goal: None }
    }
}

/// 殻への頼み。
#[derive(Debug, PartialEq, Eq)]
pub enum Wanted {
    /// 流れの方法を呼ぶ。
    Call(Invoke),
    /// 中身を 0 にしたブロックを取る。
    Alloc(u32),
    /// 読みの置き場の先頭 `count` バイトを読んで、置き場を返す。
    Take {
        /// 置き場。
        block: u32,
        /// 読む数。
        count: u32,
    },
    /// PNG の画素を広げる置き場を一つ取る。
    Room,
    /// デコーダーの `number` 番目の絵のポインタを作って出力先に書き、参照を一つ増やす。
    Show {
        /// デコーダー。
        decoder: u32,
        /// 番目。
        number: u32,
        /// 出力先。
        out: WordOut,
    },
}

/// [`Wanted`] の済み方。
#[derive(Debug, PartialEq, Eq)]
pub enum Supplied {
    /// 呼んだ方法の戻り。
    Returned(Returned),
    /// 取ったブロック (取れなければ `None`)。
    Block(Option<u32>),
    /// 読んだバイト。
    Taken(Vec<u8>),
    /// 済んだ。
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
#[derive(Clone, Debug, Save)]
pub enum Next {
    /// 読みの置き場を取った。
    Allocated(Box<Copying>, u32),
    /// 流れの方法を呼んだ。
    Called(Box<Copying>),
    /// 読みの置き場を読んだ。
    Taken(Box<Copying>, u32),
    /// 画素を広げる置き場を取った。
    Roomy(Box<Copying>),
    /// 絵のポインタを書いた。
    Shown,
}

/// ここで使うもの。
pub struct State<'a> {
    /// WIC の物。
    pub objects: &'a mut Objects,
    /// ゲストのメモリ。
    pub guest: Guest<'a>,
    /// 呼んだプログラムの番地の幅。ゲストの物の表を読むのに使う。
    pub word: Word,
}
