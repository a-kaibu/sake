//! プロセスのヒープのブロックを取り、放す頼みと、ページの領域を返す頼み。

use kome::ProcessId;

use crate::error::WinError;
use crate::guest::{Memory, Va};
use crate::step::{Ask, Halt};

/// 呼んだプロセスのメモリとヒープ。関数の途中で、頼んで戻るのを待たずにブロックを取り、放す。
pub trait Blocks: Memory {
    /// 呼んだプロセス。
    fn process(&self) -> ProcessId;

    /// `size` バイトのブロックを取る。`zeroed` なら 0 で埋める。取れなければ `None`。
    ///
    /// # Errors
    ///
    /// ヒープの覚えの失敗。
    fn take(&mut self, size: u32, zeroed: bool) -> Result<Option<u32>, Halt>;

    /// `start` のブロックを放す。ヒープのブロックでなければ偽。
    ///
    /// # Errors
    ///
    /// ヒープの覚えの失敗。
    fn give(&mut self, start: u32) -> Result<bool, Halt>;

    /// 呼んだスレッドの最後のエラーを `error` にする。
    ///
    /// # Errors
    ///
    /// 書けないスレッド環境。
    fn keep_error(&mut self, error: WinError) -> Result<(), Halt>;
}

impl<M: Blocks + ?Sized> Blocks for &mut M {
    fn process(&self) -> ProcessId {
        (**self).process()
    }

    fn take(&mut self, size: u32, zeroed: bool) -> Result<Option<u32>, Halt> {
        (**self).take(size, zeroed)
    }

    fn give(&mut self, start: u32) -> Result<bool, Halt> {
        (**self).give(start)
    }

    fn keep_error(&mut self, error: WinError) -> Result<(), Halt> {
        (**self).keep_error(error)
    }
}

/// この大きさ (バイト) のブロックを順に取る。0 で埋めて渡し、一つでも取れなければ取った分を返して `None`。呼んだプログラムは
/// それぞれをヒープのブロックとして返せる。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Allocate(pub Vec<u32>);

impl Ask for Allocate {
    type Reply = Option<Vec<u32>>;
}

/// プロセスのヒープのブロックを放す。ヒープのブロックでなければ偽。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Release {
    /// ブロックの番地。
    pub block: u32,
}

impl Ask for Release {
    type Reply = bool;
}

/// プロセスのヒープの一つのブロックを扱う頼み。中身は 0 で埋めない。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Heap {
    /// この大きさのブロックを取る。
    Take(u32),
    /// ブロックを放す。
    Free(u32),
    /// ブロックの頼まれた大きさを聞く。
    Size(u32),
    /// ブロックを `size` バイトにする。動けば前の中身を写す。
    Resize {
        /// ブロックの番地。
        block: u32,
        /// 新しい大きさ。
        size: u32,
    },
}

/// [`Heap`] の済み方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Heaped {
    /// 取ったか伸縮したブロック (取れなければ `None` で、前のブロックは残る)。
    Block(Option<u32>),
    /// 放せた。
    Freed(bool),
    /// 大きさ (ブロックでなければ `None`)。
    Size(Option<u32>),
    /// 伸縮する番地がブロックでない。
    Foreign,
}

impl Ask for Heap {
    type Reply = Heaped;
}

/// 確保したページの領域を順に返す。番地はそれぞれ領域の先頭。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unmap(pub Vec<Va>);

impl Ask for Unmap {
    type Reply = ();
}

/// DIB の画素のメモリを、この長さ (バイト) を覆うページで確保する (中身は 0)。先頭の番地と、確保した長さを返す。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DibPages(pub u32);

impl Ask for DibPages {
    type Reply = Mapping;
}

/// 確保したページの領域。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Mapping {
    /// 先頭の番地。
    pub base: Va,
    /// 確保した長さ (ページの倍数)。
    pub len: u32,
}
