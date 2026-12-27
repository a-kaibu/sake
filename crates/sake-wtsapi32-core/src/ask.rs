//! 処理の関数が外へ頼むこと。

use sake_winapi::step::Ask;

/// プロセスのヒープに `size` バイトのブロックを取る。取れなければ `None`。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Block {
    /// ブロックのバイトの数。
    pub size: u32,
}

impl Ask for Block {
    type Reply = Option<u32>;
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
