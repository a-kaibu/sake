//! プロセスのヒープのブロックを取り、放す頼み。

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
