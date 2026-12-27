//! 処理の関数が外へ頼むこと。

use sake_winapi::step::Ask;

/// `first` なら、最後のエラーを ERROR_ACCESS_DENIED にする。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Begin {
    /// rpcrt4 の初期化が起きたか。
    pub first: bool,
}

impl Ask for Begin {
    type Reply = ();
}

/// [`Begin`] をした後、プロセスのヒープに `size` バイトのブロックを取る。取れなければ `None`。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Block {
    /// rpcrt4 の初期化が起きたか。
    pub first: bool,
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

/// [`Begin`] をした後、次の版 4 の GUID を貰う。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Fresh {
    /// rpcrt4 の初期化が起きたか。
    pub first: bool,
}

impl Ask for Fresh {
    type Reply = [u8; 16];
}
