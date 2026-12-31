//! デコーダー作りの頼みと状態。

use sake_image::File;
use sake_save::Save;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::invoke::{Invoke, Returned};
use sake_winapi::step::Ask as Asks;

use super::heads::Head;
use super::{Animation, Idat, Markers, Opening, Reading, Sniffing, Stream, Walk};

/// 作り始める呼び出し。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Request {
    /// 流れ。
    pub stream: u32,
    /// 出力先。
    pub out: Va,
    /// WICDecodeMetadataCacheOnLoad か。
    pub on_load: bool,
}

/// 呼んだ方法の答えの受け取り方。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(super) enum Waiting {
    /// HRESULT だけ。
    Plain,
    /// Seek の書いた位置。
    Here,
    /// Stat の書いた STATSTG。
    Stat,
    /// Read の書いたブロックと読んだ数。
    Read {
        /// ヒープのブロック。
        block: u32,
        /// 頼んだ大きさ。
        len: u32,
    },
}

/// デコーダーを作る途中。
#[derive(Clone, Debug, Save)]
pub struct Making {
    /// 呼び順の状態。
    pub(super) opening: Opening,
    /// 流れ。
    pub(super) stream: u32,
    /// 出力先。
    pub(super) out: Va,
    /// 待っている答えの形。
    pub(super) waiting: Waiting,
    /// WICDecodeMetadataCacheOnLoad か。
    pub(super) on_load: bool,
    /// 見出しを読んだ後、塊をたどっているところ。
    pub(super) walking: Option<Walking>,
    /// JPEG の見出しを読んだ後、塊の読み手が項目を読んでいるところ。
    pub(super) marking: Option<Markers>,
}

/// 見出しを読み終えて、塊をたどる途中。
#[derive(Clone, Debug, Save)]
pub(super) struct Walking {
    /// 呼び順の状態。
    pub(super) walk: Walk,
    /// 読んだ見出しの終わりの所。
    pub(super) head: Head,
    /// たどり終えて、メタデータを読んでいるところ。
    pub(super) reading: Option<Reading>,
}

/// 作るデコーダーの、画素を読む道具。
#[derive(Debug)]
pub enum Extra {
    /// PNG の画素の塊。
    Png(Box<Idat>),
    /// BMP。
    Bitmap,
    /// JPEG の読み具合。
    Jpeg(Box<Stream>),
    /// GIF の読み具合。
    Gif(Box<Animation>),
}

/// 読み終えた見出しから作るデコーダー。
#[derive(Debug)]
pub struct Found {
    /// 流れ。
    pub stream: u32,
    /// 出力先。
    pub out: Va,
    /// 呼ばれたときの流れの位置。
    pub base: u64,
    /// 読んだ中身。
    pub data: Vec<u8>,
    /// 読んだファイル。
    pub file: File,
    /// 画素を読む道具。
    pub extra: Extra,
}

/// 殻への頼み。
#[derive(Debug)]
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
    /// デコーダーを探した跡を残す。
    Searched,
    /// デコーダーを作って出力先に書く。
    Hand(Box<Found>),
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

impl Asks for Wanted {
    type Reply = Supplied;
}

/// 頼みが済んだ後の続き。
#[derive(Clone, Debug, Save)]
pub enum Next {
    /// 読みの置き場を取った。
    Allocated(Box<Making>, u32),
    /// 流れの方法を呼んだ。
    Called(Box<Making>),
    /// 読みの置き場を読んだ。
    Taken(Box<Making>, u32),
    /// デコーダーを探した跡を残した。
    Refused(u32),
    /// デコーダーを作った。
    Handed,
}

/// ここで使うもの。
pub struct State<'a> {
    /// 次の名乗りの大きさ。
    pub sniffing: &'a mut Sniffing,
    /// ゲストのメモリ。
    pub guest: Guest<'a>,
}
