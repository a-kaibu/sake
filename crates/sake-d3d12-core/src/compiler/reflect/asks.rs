//! 反映が殻に頼むこと。

use sake_winapi::step::Ask;

use super::objects::{Nothing, Owned};

/// 反映 1 個と、定数バッファ・変数・型ごとのオブジェクトと、入れ物の写しのブロックを作る頼み。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NewReflection {
    /// 入れ物の写し。
    pub bytes: Vec<u8>,
    /// 定数バッファの数。
    pub buffers: usize,
    /// 変数の数。
    pub variables: usize,
    /// 型の数。
    pub types: usize,
}

/// [`NewReflection`] で作ったもの。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Made {
    /// 反映の番地。
    pub this: u32,
    /// 写しの先頭。
    pub block: u32,
    /// 作ったオブジェクト。
    pub owned: Owned,
}

impl Ask for NewReflection {
    type Reply = Made;
}

/// 消えた反映のブロックと区画を返す頼み。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FreeReflection {
    /// 反映の番地。
    pub this: u32,
    /// 写しの先頭。
    pub block: u32,
    /// 作っていたオブジェクト。
    pub owned: Owned,
}

impl Ask for FreeReflection {
    type Reply = ();
}

/// 無いもののオブジェクトの組を作る頼み。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MakeNothing;

impl Ask for MakeNothing {
    type Reply = Nothing;
}
