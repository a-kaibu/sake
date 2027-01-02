//! シェーダーが宣言した資源の口の形と、命令が指す口。
use super::*;
use super::super::element::Class;

/// 計算の段の読み書きするバッファの、要素の並べ方。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Layout {
    /// 型のある要素。宣言の答えの型を持つ (順番の無い見え方と計算の段は符号の無い整数)。
    Typed(Class),
    /// 番地で引くバイトの並び。
    Raw,
    /// 大きさの決まった構造の並び。
    Structured(u32),
}

/// 計算の段のバッファの口の宣言。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Binding {
    /// 順番の無い見え方の口 (`u`) か、読むだけの口 (`t`)。
    pub written: bool,
    /// 口の番号。
    pub slot: u32,
    /// 並べ方。
    pub layout: Layout,
}

/// 読み書きの命令の相手の置き場所。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Space {
    /// 読むだけの口 (`t`)。
    Read,
    /// 順番の無い見え方の口 (`u`)。
    Written,
    /// 組の糸が分け持つ記憶 (`g`)。
    Shared,
}

/// 組の糸が分け持つ記憶の一つの宣言。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Shared {
    /// 番号。
    pub slot: u32,
    /// 並べ方。
    pub layout: Layout,
    /// 全体のバイト数。
    pub bytes: u32,
}

/// 読み書きの命令の相手のバッファ。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Source {
    /// 置き場所の種類。
    pub(in crate::shading) space: Space,
    /// 口の番号。
    pub(in crate::shading) slot: u32,
    /// 構造一つのバイト数 (生の並びは使わない)。
    pub(in crate::shading) stride: u32,
}
