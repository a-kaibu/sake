//! シェーダーが宣言した資源の口の形と、命令が指す口。
use super::*;

/// 計算の段の読み書きするバッファの、要素の並べ方。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Layout {
    /// 型のある、符号の無い 32 ビットの整数の要素。
    #[save(1)]
    Typed,
    /// 番地で引くバイトの並び。
    #[save(2)]
    Raw,
    /// 大きさの決まった構造の並び。
    #[save(3)]
    Structured(#[save(1)] u32),
}

/// 計算の段のバッファの口の宣言。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Binding {
    /// 順番の無い見え方の口 (`u`) か、読むだけの口 (`t`)。
    #[save(1)]
    pub written: bool,
    /// 口の番号。
    #[save(2)]
    pub slot: u32,
    /// 並べ方。
    #[save(3)]
    pub layout: Layout,
}

/// 読み書きの命令の相手の置き場所。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Space {
    /// 読むだけの口 (`t`)。
    #[save(1)]
    Read,
    /// 順番の無い見え方の口 (`u`)。
    #[save(2)]
    Written,
    /// 組の糸が分け持つ記憶 (`g`)。
    #[save(3)]
    Shared,
}

/// 組の糸が分け持つ記憶の一つの宣言。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Shared {
    /// 番号。
    #[save(1)]
    pub slot: u32,
    /// 並べ方。
    #[save(2)]
    pub layout: Layout,
    /// 全体のバイト数。
    #[save(3)]
    pub bytes: u32,
}

/// 読み書きの命令の相手のバッファ。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Source {
    /// 置き場所の種類。
    #[save(1)]
    pub(in crate::shading) space: Space,
    /// 口の番号。
    #[save(2)]
    pub(in crate::shading) slot: u32,
    /// 構造一つのバイト数 (生の並びは使わない)。
    #[save(3)]
    pub(in crate::shading) stride: u32,
}
