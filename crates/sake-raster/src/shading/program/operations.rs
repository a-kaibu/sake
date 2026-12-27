//! 命令の演算と段。

use super::*;

/// 引数一つの命令。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(in crate::shading) enum Unary {
    /// 写す。
    #[save(1)]
    Move,
    /// 2 の冪。
    #[save(2)]
    Exp,
    /// 小数の部分。
    #[save(3)]
    Fraction,
    /// 小数を捨てた、符号のある整数。
    #[save(4)]
    ToInt,
    /// 小数を捨てた、符号の無い整数。
    #[save(5)]
    ToUint,
    /// 符号のある整数から。
    #[save(6)]
    FromInt,
    /// 符号の無い整数から。
    #[save(7)]
    FromUint,
    /// 2 を底とする対数。
    #[save(8)]
    Log,
    /// 最も近い整数 (半分は偶数)。
    #[save(9)]
    Nearest,
    /// 床。
    #[save(10)]
    Floor,
    /// 天井。
    #[save(11)]
    Ceil,
    /// 0 へ向けて捨てる。
    #[save(12)]
    Trunc,
    /// 平方根の逆数。
    #[save(13)]
    InverseRoot,
    /// 平方根。
    #[save(14)]
    Root,
    /// 全てのビットの逆。
    #[save(15)]
    Not,
    /// 整数の符号を変える。
    #[save(16)]
    Negate,
}

/// 引数二つの命令。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(in crate::shading) enum Binary {
    /// 和。
    #[save(1)]
    Add,
    /// 積。
    #[save(2)]
    Mul,
    /// 商。
    #[save(3)]
    Div,
    /// 小さい方。
    #[save(4)]
    Min,
    /// 大きい方。
    #[save(5)]
    Max,
    /// 等しい。
    #[save(6)]
    Equal,
    /// 等しくない。
    #[save(7)]
    Unequal,
    /// 小さい。
    #[save(8)]
    Less,
    /// 小さくない。
    #[save(9)]
    AtLeast,
    /// ビットの積。
    #[save(10)]
    And,
    /// ビットの和。
    #[save(11)]
    Or,
    /// ビットの排他的な和。
    #[save(12)]
    Xor,
    /// 整数の和。
    #[save(13)]
    AddInt,
    /// 整数の差 (符号の印のある和)。
    #[save(14)]
    SubtractInt,
    /// 整数が等しい。
    #[save(15)]
    EqualInt,
    /// 整数が等しくない。
    #[save(16)]
    UnequalInt,
    /// 符号のある整数が小さい。
    #[save(17)]
    LessInt,
    /// 符号のある整数が小さくない。
    #[save(18)]
    AtLeastInt,
    /// 符号のある整数の小さい方。
    #[save(19)]
    MinInt,
    /// 符号のある整数の大きい方。
    #[save(20)]
    MaxInt,
    /// 符号の無い整数が小さい。
    #[save(21)]
    LessUint,
    /// 符号の無い整数が小さくない。
    #[save(22)]
    AtLeastUint,
    /// 左へずらす。
    #[save(23)]
    Left,
    /// 符号を保って右へずらす。
    #[save(24)]
    Right,
    /// 0 を入れて右へずらす。
    #[save(25)]
    RightUint,
    /// 符号の無い整数の小さい方。
    #[save(26)]
    MinUint,
    /// 符号の無い整数の大きい方。
    #[save(27)]
    MaxUint,
}

impl Binary {
    /// 整数の命令か。
    ///
    /// # 契約
    /// - 後: 引数を単精度でない語として読む命令なら真 @test(the_used_shaders_are_read)
    pub(in crate::shading) const fn integral(self) -> bool {
        !matches!(self, Binary::Add | Binary::Mul | Binary::Div | Binary::Min | Binary::Max | Binary::Equal | Binary::Unequal | Binary::Less | Binary::AtLeast)
    }
}

/// 標本する段の決め方。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(in crate::shading) enum Lod {
    /// 隣の画素との座標の差から。
    #[save(1)]
    Slopes,
    /// 渡した段。
    #[save(2)]
    Given(#[save(1)] Read),
}

/// 標本する命令。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(in crate::shading) struct Sample {
    /// 書く先。
    #[save(1)]
    pub(in crate::shading) to: Write,
    /// 座標。
    #[save(2)]
    pub(in crate::shading) at: Read,
    /// 資源の口。
    #[save(3)]
    pub(in crate::shading) view: usize,
    /// 標本の並べ替え。
    #[save(4)]
    pub(in crate::shading) parts: [usize; PARTS],
    /// 取り方の口。
    #[save(5)]
    pub(in crate::shading) sampler: usize,
    /// 段の決め方。
    #[save(6)]
    pub(in crate::shading) lod: Lod,
}


/// システムの作る入力の値。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(in crate::shading) enum System {
    /// 画素の位置 (SV_Position)。
    #[save(1)]
    Position,
    /// 頂点の番号 (SV_VertexID)。
    #[save(2)]
    VertexId,
    /// インスタンスの番号 (SV_InstanceID)。
    #[save(3)]
    InstanceId,
    /// 全ての組を通した糸の番号 (SV_DispatchThreadID)。
    #[save(4)]
    ThreadId,
    /// 組の番号 (SV_GroupID)。
    #[save(5)]
    GroupId,
    /// 組の中の糸の番号 (SV_GroupThreadID)。
    #[save(6)]
    ThreadInGroup,
    /// 組の中の糸の通し番号 (SV_GroupIndex)。
    #[save(7)]
    FlatInGroup,
}
