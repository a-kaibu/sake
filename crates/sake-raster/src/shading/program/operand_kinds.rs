//! 命令の引数の置き場と値。

use super::*;

/// レジスタの置き場所。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(in crate::shading) enum Place {
    /// 一時のレジスタ。
    Temp(usize),
    /// 入力。
    Input(usize),
    /// 出力。
    Output(usize),
    /// 定数のバッファの口と、その中の番号。
    Constant(usize, usize),
    /// 番号で引く一時の並びと、その中の番号。
    Array(usize, usize),
    /// シェーダーの持つ定数の並びの中の番号。
    Table(usize),
    /// 画素の深さ。
    Depth,
}

/// 番号に足す一時のレジスタの要素。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(in crate::shading) struct Moved {
    /// 番号を持つ一時のレジスタ。
    pub(in crate::shading) temp: usize,
    /// その要素。
    pub(in crate::shading) part: usize,
}

/// 読む値。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(in crate::shading) enum Value {
    /// 即値の四つの要素。
    Literal([u32; PARTS]),
    /// レジスタの、並べ替えた四つの要素。
    Register {
        /// 置き場所。
        place: Place,
        /// 番号に足す値。
        moved: Option<Moved>,
        /// 要素の番号。
        parts: [usize; PARTS],
    },
}

/// 読む引数。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(in crate::shading) struct Read {
    /// 値。
    pub(in crate::shading) value: Value,
    /// 絶対値にするか。
    pub(in crate::shading) absolute: bool,
    /// 符号を変えるか (絶対値の後)。
    pub(in crate::shading) negative: bool,
}

/// 書く引数。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(in crate::shading) struct Write {
    /// 置き場所。`None` は捨てる (null)。
    pub(in crate::shading) place: Option<Place>,
    /// 番号に足す値。
    pub(in crate::shading) moved: Option<Moved>,
    /// 書く要素。
    pub(in crate::shading) mask: [bool; PARTS],
    /// 0 から 1 に収めるか。
    pub(in crate::shading) saturate: bool,
}
