//! シェーダーの命令の語 (SHDR・SHEX の区画、版 4) を、実行する形の命令に読む。
//!
//! 語の並びは d3d11TokenizedProgramFormat.hpp (Windows SDK) のもの。受けるのは、実機と答えを比べた命令だけで、他は読まない。

pub(in crate::win) mod reader;

use super::super::d3d11::dxbc::Stage;

/// 一つのレジスタの要素の数。
pub(super) const PARTS: usize = 4;

/// レジスタの置き場所。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Place {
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
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Moved {
    /// 番号を持つ一時のレジスタ。
    pub(super) temp: usize,
    /// その要素。
    pub(super) part: usize,
}

/// 読む値。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Value {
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
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Read {
    /// 値。
    pub(super) value: Value,
    /// 絶対値にするか。
    pub(super) absolute: bool,
    /// 符号を変えるか (絶対値の後)。
    pub(super) negative: bool,
}

/// 書く引数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Write {
    /// 置き場所。`None` は捨てる (null)。
    pub(super) place: Option<Place>,
    /// 番号に足す値。
    pub(super) moved: Option<Moved>,
    /// 書く要素。
    pub(super) mask: [bool; PARTS],
    /// 0 から 1 に収めるか。
    pub(super) saturate: bool,
}

/// 引数一つの命令。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Unary {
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
}

/// 引数二つの命令。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Binary {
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
}

impl Binary {
    /// 整数の命令か。
    ///
    /// # 契約
    /// - 後: 引数を単精度でない語として読む命令なら真 @test(the_used_shaders_are_read)
    #[flux_rs::spec(fn(Self) -> bool)]
    const fn integral(self) -> bool {
        !matches!(self, Binary::Add | Binary::Mul | Binary::Div | Binary::Min | Binary::Max | Binary::Equal | Binary::Unequal | Binary::Less | Binary::AtLeast)
    }
}

/// 標本する段の決め方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Lod {
    /// 隣の画素との座標の差から。
    Slopes,
    /// 渡した段。
    Given(Read),
}

/// 標本する命令。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Sample {
    /// 書く先。
    pub(super) to: Write,
    /// 座標。
    pub(super) at: Read,
    /// 資源の口。
    pub(super) view: usize,
    /// 標本の並べ替え。
    pub(super) parts: [usize; PARTS],
    /// 取り方の口。
    pub(super) sampler: usize,
    /// 段の決め方。
    pub(super) lod: Lod,
}

/// 命令。飛び先は命令の番号。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Step {
    /// 引数一つ。
    One(Unary, Write, Read),
    /// 引数二つ。
    Two(Binary, Write, Read, Read),
    /// 積に足す。
    Mad(Write, Read, Read, Read),
    /// 一つ目が 0 でなければ二つ目、0 なら三つ目。
    Choose(Write, Read, Read, Read),
    /// 初めの幾つかの要素の内積。
    Dot(usize, Write, Read, Read),
    /// 標本。
    Sample(Sample),
    /// 条件の真偽が合わない画素を捨てる印 (0 でないと捨てるなら真)。
    Discard(bool, Read),
    /// 条件が合う画素だけ続ける。合う画素が無ければ飛ぶ。
    If(bool, Read, usize),
    /// 残りの画素に替わる。無ければ飛ぶ。
    Else(usize),
    /// 条件の終わり。
    EndIf,
    /// 繰り返しの初め。
    Loop,
    /// 条件が合う画素は繰り返しから出る。
    Leave(bool, Read),
    /// 続ける画素があれば初めへ飛ぶ。
    EndLoop(usize),
    /// 終わり。
    Return,
}

/// システムの作る入力の値。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum System {
    /// 画素の位置 (SV_Position)。
    Position,
}

/// 読んだシェーダー。
#[derive(Debug, PartialEq, Eq)]
pub(in crate::win) struct Recipe {
    /// 段。
    pub(super) stage: Stage,
    /// 命令。
    pub(super) steps: Vec<Step>,
    /// 一時のレジスタの数。
    pub(super) temps: usize,
    /// 番号で引く並びの長さ。
    pub(super) arrays: Vec<usize>,
    /// 入力のレジスタの数。
    pub(super) inputs: usize,
    /// 出力のレジスタの数。
    pub(super) outputs: usize,
    /// 画素シェーダーの読む、頂点から来る入力のレジスタと要素。
    pub(super) reads: Vec<(usize, usize)>,
    /// システムの作る入力のレジスタ。
    pub(super) systems: Vec<(usize, System)>,
    /// 位置の出力のレジスタ (頂点)。
    pub(super) position: Option<usize>,
    /// シェーダーの持つ定数の並び。
    pub(super) table: Vec<[u32; PARTS]>,
    /// 定数のバッファの口と、読む数。
    pub(super) buffers: Vec<(u32, u32)>,
    /// 取り方の口。
    pub(super) pickers: Vec<u32>,
    /// 2D の資源の口。
    pub(super) views: Vec<u32>,
    /// 深さを書くか。
    pub(super) depth: bool,
    /// 画素を捨てるか。
    pub(super) discards: bool,
}

impl Recipe {
    /// 読む定数のバッファの口と、読む数。
    ///
    /// # 契約
    /// - 後: 宣言の順 @test(the_used_shaders_are_read)
    ///
    /// 篩型で絞らない: 口の番号はどの値でも (写すだけ)
    #[flux_rs::spec(fn(&Self) -> Vec<(u32, u32)>)]
    pub(in crate::win) fn constants(&self) -> Vec<(u32, u32)> {
        self.buffers.clone()
    }

    /// 標本する 2D の資源の口。
    ///
    /// # 契約
    /// - 後: 宣言の順 @test(the_used_shaders_are_read)
    ///
    /// 篩型で絞らない: 口の番号はどの値でも (写すだけ)
    #[flux_rs::spec(fn(&Self) -> &[u32])]
    pub(in crate::win) fn views(&self) -> &[u32] {
        &self.views
    }

    /// 使う取り方の口。
    ///
    /// # 契約
    /// - 後: 宣言の順 @test(the_used_shaders_are_read)
    ///
    /// 篩型で絞らない: 口の番号はどの値でも (写すだけ)
    #[flux_rs::spec(fn(&Self) -> &[u32])]
    pub(in crate::win) fn samplers(&self) -> &[u32] {
        &self.pickers
    }

    /// 頂点バッファから来る入力があるか。
    ///
    /// # 契約
    /// - 後: 入力のレジスタを読めば真 @test(the_used_shaders_are_read)
    #[flux_rs::spec(fn(&Self) -> bool)]
    pub(in crate::win) const fn fed(&self) -> bool {
        self.inputs != 0
    }
}
