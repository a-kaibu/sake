//! テクスチャを読む命令の形。

use sake_save::Save;

use super::{Form, Lod, PARTS, Read, Write};

/// 標本する命令。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(in crate::shading) struct Sample {
    /// 資源の口の宣言した次元。
    pub(in crate::shading) form: Form,
    /// 書く先。
    pub(in crate::shading) to: Write,
    /// 座標。
    pub(in crate::shading) at: Read,
    /// 資源の口。
    pub(in crate::shading) view: usize,
    /// 標本の並べ替え。
    pub(in crate::shading) parts: [usize; PARTS],
    /// 取り方の口。
    pub(in crate::shading) sampler: usize,
    /// 段の決め方。
    pub(in crate::shading) lod: Lod,
    /// 比べる標本の基準の値。
    pub(in crate::shading) reference: Option<Read>,
    /// 列・行・奥行きの、テクセルの番号に足すずれ。
    pub(in crate::shading) moved: [i32; 3],
}


/// テクスチャのテクセルを整数の番地で読む命令 (ld)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(in crate::shading) struct TexelLoad {
    /// 書く先。
    pub(in crate::shading) to: Write,
    /// 番地。要素は列・行・奥行きか枚・段。
    pub(in crate::shading) at: Read,
    /// 資源の口。
    pub(in crate::shading) view: usize,
    /// テクセルの並べ替え。
    pub(in crate::shading) parts: [usize; PARTS],
    /// 列・行・奥行きに足すずれ。
    pub(in crate::shading) offset: [i32; 3],
    /// 資源の口の宣言した次元。
    pub(in crate::shading) form: Form,
}

/// 大きさを読む命令の答えの型。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(in crate::shading) enum Answer {
    /// 小数。
    Float,
    /// 幅・高さ・奥行きを逆数にした小数 (枚と段の数はそのまま)。
    Reciprocal,
    /// 符号の無い整数。
    Integer,
}

/// テクスチャの段の大きさを読む命令 (resinfo)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(in crate::shading) struct SizeAsk {
    /// 書く先。
    pub(in crate::shading) to: Write,
    /// 段の番号。
    pub(in crate::shading) level: Read,
    /// 資源の口。
    pub(in crate::shading) view: usize,
    /// 答えの並べ替え。
    pub(in crate::shading) parts: [usize; PARTS],
    /// 資源の口の宣言した次元。
    pub(in crate::shading) form: Form,
    /// 答えの型。
    pub(in crate::shading) answer: Answer,
}

/// 四つのテクセルをまとめて読むときの、テクセルの番号に足すずれ。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(in crate::shading) enum Shift {
    /// 命令の語に在る値。
    Fixed([i32; 3]),
    /// レジスタの値 (x が列、y が行。それぞれ下の 6 ビットを 2 の補数で読む)。
    Given(Read),
}

/// 一番大きい段の隣り合う四つのテクセルの、一つの要素を読む命令 (gather4、gather4_c、gather4_po、gather4_po_c)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(in crate::shading) struct Gather {
    /// 書く先。
    pub(in crate::shading) to: Write,
    /// 座標。
    pub(in crate::shading) at: Read,
    /// 資源の口。
    pub(in crate::shading) view: usize,
    /// 答えの並べ替え。
    pub(in crate::shading) parts: [usize; PARTS],
    /// 取り方の口。
    pub(in crate::shading) sampler: usize,
    /// 読む要素。
    pub(in crate::shading) channel: usize,
    /// 比べる読みの基準の値。
    pub(in crate::shading) reference: Option<Read>,
    /// テクセルの番号に足すずれ。
    pub(in crate::shading) shift: Shift,
}
