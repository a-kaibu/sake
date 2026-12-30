//! d3dx9 の COM の物の処理が外に頼むこと。

use sake_winapi::invoke::Invoke;
use sake_winapi::step::Ask;

/// 区画を作る物の種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Face {
    /// ID3DXMatrixStack。
    MatrixStack,
    /// ID3DXConstantTable。
    ConstantTable,
}

/// 外に頼むこと。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Need {
    /// この大きさのヒープのブロックを取る。答えは番地。
    Take(u32),
    /// ヒープのブロックを返す。答えは使わない。
    Return(u32),
    /// 区画を作る。答えは番地。
    Face(Face),
    /// 区画を返す。答えは使わない。
    Discard(u32),
    /// ゲストの関数を呼ぶ。答えは戻り値。
    Call(Invoke),
}

impl Ask for Need {
    type Reply = u32;
}
