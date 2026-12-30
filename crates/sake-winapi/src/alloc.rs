//! プロセスのヒープのブロックを取り、放す頼みと、ページの領域を返す頼み。

use crate::guest::Va;
use crate::step::Ask;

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
