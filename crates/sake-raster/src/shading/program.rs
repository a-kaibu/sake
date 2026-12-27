//! シェーダーの命令の語 (SHDR・SHEX の区画、版 4) を、実行する形の命令に読む。
//!
//! 語の並びは d3d11TokenizedProgramFormat.hpp (Windows SDK) のもの。受けるのは、実機と答えを比べた命令だけで、他は読まない。

use sake_save::Save;

pub mod reader;


/// 一つのレジスタの要素の数。
pub(super) const PARTS: usize = 4;

/// レジスタの置き場所。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(super) enum Place {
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
pub(super) struct Moved {
    /// 番号を持つ一時のレジスタ。
    #[save(1)]
    pub(super) temp: usize,
    /// その要素。
    #[save(2)]
    pub(super) part: usize,
}

/// 読む値。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(super) enum Value {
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
pub(super) struct Read {
    /// 値。
    #[save(1)]
    pub(super) value: Value,
    /// 絶対値にするか。
    #[save(2)]
    pub(super) absolute: bool,
    /// 符号を変えるか (絶対値の後)。
    #[save(3)]
    pub(super) negative: bool,
}

/// 書く引数。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(super) struct Write {
    /// 置き場所。`None` は捨てる (null)。
    #[save(1)]
    pub(super) place: Option<Place>,
    /// 番号に足す値。
    #[save(2)]
    pub(super) moved: Option<Moved>,
    /// 書く要素。
    #[save(3)]
    pub(super) mask: [bool; PARTS],
    /// 0 から 1 に収めるか。
    #[save(4)]
    pub(super) saturate: bool,
}

/// 引数一つの命令。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(super) enum Unary {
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
pub(super) enum Binary {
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
    pub(super) const fn integral(self) -> bool {
        !matches!(self, Binary::Add | Binary::Mul | Binary::Div | Binary::Min | Binary::Max | Binary::Equal | Binary::Unequal | Binary::Less | Binary::AtLeast)
    }
}

/// 標本する段の決め方。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(super) enum Lod {
    /// 隣の画素との座標の差から。
    #[save(1)]
    Slopes,
    /// 渡した段。
    #[save(2)]
    Given(#[save(1)] Read),
}

/// 標本する命令。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(super) struct Sample {
    /// 書く先。
    #[save(1)]
    pub(super) to: Write,
    /// 座標。
    #[save(2)]
    pub(super) at: Read,
    /// 資源の口。
    #[save(3)]
    pub(super) view: usize,
    /// 標本の並べ替え。
    #[save(4)]
    pub(super) parts: [usize; PARTS],
    /// 取り方の口。
    #[save(5)]
    pub(super) sampler: usize,
    /// 段の決め方。
    #[save(6)]
    pub(super) lod: Lod,
}

/// 命令。飛び先は命令の番号。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(super) enum Step {
    /// 引数一つ。
    #[save(1)]
    One(#[save(1)] Unary, #[save(2)] Write, #[save(3)] Read),
    /// 引数二つ。
    #[save(2)]
    Two(#[save(1)] Binary, #[save(2)] Write, #[save(3)] Read, #[save(4)] Read),
    /// 積に足す。
    #[save(3)]
    Mad(#[save(1)] Write, #[save(2)] Read, #[save(3)] Read, #[save(4)] Read),
    /// 一つ目が 0 でなければ二つ目、0 なら三つ目。
    #[save(4)]
    Choose(#[save(1)] Write, #[save(2)] Read, #[save(3)] Read, #[save(4)] Read),
    /// 初めの幾つかの要素の内積。
    #[save(5)]
    Dot(#[save(1)] usize, #[save(2)] Write, #[save(3)] Read, #[save(4)] Read),
    /// 標本。
    #[save(6)]
    Sample(#[save(1)] Sample),
    /// 条件の真偽が合わない画素を捨てる印 (0 でないと捨てるなら真)。
    #[save(7)]
    Discard(#[save(1)] bool, #[save(2)] Read),
    /// 条件が合う画素だけ続ける。合う画素が無ければ飛ぶ。
    #[save(8)]
    If(#[save(1)] bool, #[save(2)] Read, #[save(3)] usize),
    /// 残りの画素に替わる。無ければ飛ぶ。
    #[save(9)]
    Else(#[save(1)] usize),
    /// 条件の終わり。
    #[save(10)]
    EndIf,
    /// 繰り返しの初め。
    #[save(11)]
    Loop,
    /// 条件が合う画素は繰り返しから出る。
    #[save(12)]
    Leave(#[save(1)] bool, #[save(2)] Read),
    /// 続ける画素があれば初めへ飛ぶ。
    #[save(13)]
    EndLoop(#[save(1)] usize),
    /// 終わり。
    #[save(14)]
    Return,
    /// 整数の積に足す (下の 32 ビット。符号の有無で同じ)。
    #[save(15)]
    IntMad(#[save(1)] Write, #[save(2)] Read, #[save(3)] Read, #[save(4)] Read),
    /// 整数の積の上の 32 ビットと下の 32 ビット。一つ目が真なら符号がある。
    #[save(16)]
    Product(#[save(1)] bool, #[save(2)] Write, #[save(3)] Write, #[save(4)] Read, #[save(5)] Read),
    /// 符号の無い整数の商と余り。0 で割ると両方とも全てのビットが 1。
    #[save(17)]
    Quotient(#[save(1)] Write, #[save(2)] Write, #[save(3)] Read, #[save(4)] Read),
    /// 型のある順番の無い見え方の口の、番地の要素へ値を書く (store_uav_typed)。
    #[save(18)]
    Store(#[save(1)] usize, #[save(2)] Read, #[save(3)] Read),
    /// バッファの構造の番号とその中の位置から語を読み、並べ替えて書く。
    #[save(19)]
    Load(#[save(1)] Write, #[save(2)] Source, #[save(3)] Read, #[save(4)] Read, #[save(5)] [usize; PARTS]),
    /// バッファの構造の番号とその中の位置へ、値の初めから数だけの語を書く。
    #[save(20)]
    Poke(#[save(1)] Source, #[save(2)] usize, #[save(3)] Read, #[save(4)] Read, #[save(5)] Read),
    /// 型のあるバッファの要素を読み、並べ替えて書く。
    #[save(21)]
    Fetch(#[save(1)] Write, #[save(2)] Source, #[save(3)] Read, #[save(4)] [usize; PARTS]),
    /// 口の隠れた数えを一つ足して前の値を書くか、一つ引いて後の値を書く。
    #[save(22)]
    Count(#[save(1)] Write, #[save(2)] u32, #[save(3)] bool),
}

/// システムの作る入力の値。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(super) enum System {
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

/// 動かすシェーダーの段。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Stage {
    /// 頂点。
    #[save(1)]
    Vertex,
    /// 画素。
    #[save(2)]
    Pixel,
    /// 計算。
    #[save(3)]
    Compute,
}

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

/// 読み書きの命令の相手のバッファ。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Source {
    /// 順番の無い見え方の口 (`u`) か、読むだけの口 (`t`)。
    #[save(1)]
    pub(super) written: bool,
    /// 口の番号。
    #[save(2)]
    pub(super) slot: u32,
    /// 構造一つのバイト数 (生の並びは使わない)。
    #[save(3)]
    pub(super) stride: u32,
}

/// 読んだシェーダー。
#[derive(Debug, PartialEq, Eq, Save)]
pub struct Recipe {
    /// 段。
    #[save(1)]
    pub(super) stage: Stage,
    /// 命令。
    #[save(2)]
    pub(super) steps: Vec<Step>,
    /// 一時のレジスタの数。
    #[save(3)]
    pub(super) temps: usize,
    /// 番号で引く並びの長さ。
    #[save(4)]
    pub(super) arrays: Vec<usize>,
    /// 入力のレジスタの数。
    #[save(5)]
    pub(super) inputs: usize,
    /// 出力のレジスタの数。
    #[save(6)]
    pub(super) outputs: usize,
    /// 画素シェーダーの読む、頂点から来る入力のレジスタと要素。
    #[save(7)]
    pub(super) reads: Vec<(usize, usize)>,
    /// 画素の段の、補間しない入力 (レジスタと要素)。
    #[save(16, absent = Vec::new())]
    pub(super) holds: Vec<(usize, usize)>,
    /// システムの作る入力のレジスタ。
    #[save(8)]
    pub(super) systems: Vec<(usize, System)>,
    /// 位置の出力のレジスタ (頂点)。
    #[save(9)]
    pub(super) position: Option<usize>,
    /// シェーダーの持つ定数の並び。
    #[save(10)]
    pub(super) table: Vec<[u32; PARTS]>,
    /// 定数のバッファの口と、読む数。
    #[save(11)]
    pub(super) buffers: Vec<(u32, u32)>,
    /// 取り方の口。
    #[save(12)]
    pub(super) pickers: Vec<u32>,
    /// 2D の資源の口。
    #[save(13)]
    pub(super) views: Vec<u32>,
    /// 深さを書くか。
    #[save(14)]
    pub(super) depth: bool,
    /// 画素を捨てるか。
    #[save(15)]
    pub(super) discards: bool,
    /// 計算の段の、一つの組の糸の数 (x・y・z)。
    #[save(17, absent = [0; 3])]
    pub(super) group: [u32; 3],
    /// 書く順番の無い見え方の口。
    #[save(18, absent = Vec::new())]
    pub(super) stores: Vec<u32>,
    /// 計算の段の、バッファを読み書きする口の宣言 (型のある順番の無い見え方の口は `stores` だけに在る)。
    #[save(19, absent = Vec::new())]
    pub(super) bindings: Vec<Binding>,
}

impl Recipe {
    /// 読む定数のバッファの口と、読む数。
    ///
    /// # 契約
    /// - 後: 宣言の順 @test(the_used_shaders_are_read)
    #[must_use]
    pub fn constants(&self) -> Vec<(u32, u32)> {
        self.buffers.clone()
    }

    /// 標本する 2D の資源の口。
    ///
    /// # 契約
    /// - 後: 宣言の順 @test(the_used_shaders_are_read)
    #[must_use]
    pub fn views(&self) -> &[u32] {
        &self.views
    }

    /// 使う取り方の口。
    ///
    /// # 契約
    /// - 後: 宣言の順 @test(the_used_shaders_are_read)
    #[must_use]
    pub fn samplers(&self) -> &[u32] {
        &self.pickers
    }

    /// 書く順番の無い見え方の口。
    ///
    /// # 契約
    /// - 後: 宣言の順 @test(a_compute_shader_is_read)
    #[must_use]
    pub fn stores(&self) -> &[u32] {
        &self.stores
    }

    /// 隠れた数えを使う順番の無い見え方の口。
    ///
    /// # 契約
    /// - 後: 追記と取り出しの命令の口 @test(a_compute_shader_is_read)
    #[must_use]
    pub fn counting(&self) -> Vec<u32> {
        self.steps.iter().filter_map(|step| if let Step::Count(_, slot, _) = step { Some(*slot) } else { None }).collect()
    }

    /// 読み書きするバッファの口の宣言の全て。
    ///
    /// # 契約
    /// - 後: 型のある順番の無い見え方の口と、他の口の宣言 @test(a_compute_shader_is_read)
    #[must_use]
    pub fn bindings(&self) -> Vec<Binding> {
        let mut all = self.bindings.clone();
        for &slot in &self.stores {
            if !all.iter().any(|binding| binding.written && binding.slot == slot) {
                all.push(Binding { written: true, slot, layout: Layout::Typed });
            }
        }
        all
    }

    /// 頂点バッファから来る入力があるか。
    ///
    /// # 契約
    /// - 後: 入力のレジスタを読めば真 @test(the_used_shaders_are_read)
    #[must_use]
    pub const fn fed(&self) -> bool {
        self.inputs != 0
    }
}
