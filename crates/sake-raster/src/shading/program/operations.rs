//! 命令の演算と段。

use super::*;

/// 引数一つの命令。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(in crate::shading) enum Unary {
    /// 写す。
    Move,
    /// 2 の冪。
    Exp,
    /// 小数の部分。
    Fraction,
    /// 小数を捨てた、符号のある整数。
    ToInt,
    /// 小数を捨てた、符号の無い整数。
    ToUint,
    /// 符号のある整数から。
    FromInt,
    /// 符号の無い整数から。
    FromUint,
    /// 2 を底とする対数。
    Log,
    /// 最も近い整数 (半分は偶数)。
    Nearest,
    /// 床。
    Floor,
    /// 天井。
    Ceil,
    /// 0 へ向けて捨てる。
    Trunc,
    /// 平方根の逆数。
    InverseRoot,
    /// 平方根。
    Root,
    /// 全てのビットの逆。
    Not,
    /// 整数の符号を変える。
    Negate,
    /// 2×2 の画素の組の、左の列から右の列への差 (上の行で取り、組の全てに同じ値)。
    SlopeAcross,
    /// 2×2 の画素の組の、上の行から下の行への差 (左の列で取り、組の全てに同じ値)。
    SlopeDown,
    /// 逆数。
    Reciprocal,
    /// 単精度を下の 16 ビットの半精度に。
    ToHalf,
    /// 下の 16 ビットの半精度を単精度に。
    FromHalf,
    /// 1 のビットの数。
    CountBits,
    /// 上から数えた最初の 1 の位置。
    FirstHigh,
    /// 下から数えた最初の 1 の位置。
    FirstLow,
    /// 上から数えた、符号と違う最初のビットの位置。
    FirstHighSigned,
    /// ビットの並びを逆にする。
    ReverseBits,
    /// 2×2 の画素の組の、左の列から右の列への差 (行ごと)。
    SlopeAcrossFine,
    /// 2×2 の画素の組の、上の行から下の行への差 (列ごと)。
    SlopeDownFine,
}

impl Unary {
    /// 語を整数かビットの並びとして読む命令か。
    ///
    /// # 契約
    /// - 後: 整数を読む命令だけが真 @test(cases_run_on_the_cpu)
    pub(in crate::shading) const fn integral(self) -> bool {
        matches!(self, Self::FromInt | Self::FromUint | Self::Not | Self::Negate | Self::FromHalf | Self::CountBits | Self::FirstHigh | Self::FirstLow | Self::FirstHighSigned | Self::ReverseBits)
    }

    /// 画素の組の差を取る命令か (画素の段だけにある)。
    ///
    /// # 契約
    /// - 後: 差の四つの命令だけが真 @test(cases_run_on_the_cpu)
    pub(in crate::shading) const fn slopes(self) -> bool {
        matches!(self, Self::SlopeAcross | Self::SlopeDown | Self::SlopeAcrossFine | Self::SlopeDownFine)
    }
}

/// 引数二つの命令。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(in crate::shading) enum Binary {
    /// 和。
    Add,
    /// 積。
    Mul,
    /// 商。
    Div,
    /// 小さい方。
    Min,
    /// 大きい方。
    Max,
    /// 等しい。
    Equal,
    /// 等しくない。
    Unequal,
    /// 小さい。
    Less,
    /// 小さくない。
    AtLeast,
    /// ビットの積。
    And,
    /// ビットの和。
    Or,
    /// ビットの排他的な和。
    Xor,
    /// 整数の和。
    AddInt,
    /// 整数の差 (符号の印のある和)。
    SubtractInt,
    /// 整数が等しい。
    EqualInt,
    /// 整数が等しくない。
    UnequalInt,
    /// 符号のある整数が小さい。
    LessInt,
    /// 符号のある整数が小さくない。
    AtLeastInt,
    /// 符号のある整数の小さい方。
    MinInt,
    /// 符号のある整数の大きい方。
    MaxInt,
    /// 符号の無い整数が小さい。
    LessUint,
    /// 符号の無い整数が小さくない。
    AtLeastUint,
    /// 左へずらす。
    Left,
    /// 符号を保って右へずらす。
    Right,
    /// 0 を入れて右へずらす。
    RightUint,
    /// 符号の無い整数の小さい方。
    MinUint,
    /// 符号の無い整数の大きい方。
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
    Slopes,
    /// 渡した段。
    Given(Read),
    /// 0 番の段。
    Zero,
    /// 隣の画素との座標の差からの段に足す値 (sample_b)。
    Biased(Read),
    /// 渡した横と縦の傾き (sample_d)。
    Gradients(Read, Read),
}

/// 標本する命令。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(in crate::shading) struct Sample {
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

/// システムの作る入力の値。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(in crate::shading) enum System {
    /// 画素の位置 (SV_Position)。
    Position,
    /// 頂点の番号 (SV_VertexID)。
    VertexId,
    /// インスタンスの番号 (SV_InstanceID)。
    InstanceId,
    /// 全ての組を通した糸の番号 (SV_DispatchThreadID)。
    ThreadId,
    /// 組の番号 (SV_GroupID)。
    GroupId,
    /// 組の中の糸の番号 (SV_GroupThreadID)。
    ThreadInGroup,
    /// 組の中の糸の通し番号 (SV_GroupIndex)。
    FlatInGroup,
}
