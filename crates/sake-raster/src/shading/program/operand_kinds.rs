//! 命令の引数の置き場と値。

use super::*;

/// レジスタの置き場所。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(in crate::shading) enum Place {
    /// 一時のレジスタ。
    #[save(1)]
    Temp(#[save(1)] usize),
    /// 入力。
    #[save(2)]
    Input(#[save(1)] usize),
    /// 出力。
    #[save(3)]
    Output(#[save(1)] usize),
    /// 定数のバッファの口と、その中の番号。
    #[save(4)]
    Constant(#[save(1)] usize, #[save(2)] usize),
    /// 番号で引く一時の並びと、その中の番号。
    #[save(5)]
    Array(#[save(1)] usize, #[save(2)] usize),
    /// シェーダーの持つ定数の並びの中の番号。
    #[save(6)]
    Table(#[save(1)] usize),
    /// 画素の深さ。
    #[save(7)]
    Depth,
}

/// 番号に足す一時のレジスタの要素。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(in crate::shading) struct Moved {
    /// 番号を持つ一時のレジスタ。
    #[save(1)]
    pub(in crate::shading) temp: usize,
    /// その要素。
    #[save(2)]
    pub(in crate::shading) part: usize,
}

/// 読む値。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(in crate::shading) enum Value {
    /// 即値の四つの要素。
    #[save(1)]
    Literal(#[save(1)] [u32; PARTS]),
    /// レジスタの、並べ替えた四つの要素。
    #[save(2)]
    Register {
        /// 置き場所。
        #[save(1)]
        place: Place,
        /// 番号に足す値。
        #[save(2)]
        moved: Option<Moved>,
        /// 要素の番号。
        #[save(3)]
        parts: [usize; PARTS],
    },
}

/// 読む引数。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(in crate::shading) struct Read {
    /// 値。
    #[save(1)]
    pub(in crate::shading) value: Value,
    /// 絶対値にするか。
    #[save(2)]
    pub(in crate::shading) absolute: bool,
    /// 符号を変えるか (絶対値の後)。
    #[save(3)]
    pub(in crate::shading) negative: bool,
}

/// 書く引数。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(in crate::shading) struct Write {
    /// 置き場所。`None` は捨てる (null)。
    #[save(1)]
    pub(in crate::shading) place: Option<Place>,
    /// 番号に足す値。
    #[save(2)]
    pub(in crate::shading) moved: Option<Moved>,
    /// 書く要素。
    #[save(3)]
    pub(in crate::shading) mask: [bool; PARTS],
    /// 0 から 1 に収めるか。
    #[save(4)]
    pub(in crate::shading) saturate: bool,
}
