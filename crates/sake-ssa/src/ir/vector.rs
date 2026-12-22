//! 128 ビットの値 (v128) の演算。
//!
//! 一語の値と同じ番号の表に [`Node::Packed`](super::Node::Packed) として置き、番号の種類 ([`Kind`]) を
//! [`Block::well_formed`](super::Block::well_formed) が確かめる。使う側の型は [`V128`] で、一語の値と取り違えない。
//! どの演算も Wasm の SIMD の一つか数個の命令で書ける。128 ビットの値を持たない CPU の演算の型は、値の無い [`NoVector`]。

use alloc::string::String;
use core::fmt::Debug;
use core::hash::Hash;

use sake_cpu::inst::sse::{Int, Lane, Shift};
use sake_cpu::sse::lanes::{int, lane, lanewise, move_mask, shift, signed, with_lane};

use super::Value;

/// 値の種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// 一語。
    Word,
    /// 128 ビット。
    Vector,
}

/// 128 ビットの値の番号。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct V128(pub Value);

impl V128 {
    /// 番号を `map` で置き換えたもの。
    ///
    /// # 契約
    /// - 後: `map` が返した番号の 128 ビットの値 @test(vector_nodes_mean_what_the_lane_functions_compute)
    #[must_use]
    pub fn map(self, map: impl FnOnce(Value) -> Value) -> V128 {
        V128(map(self.0))
    }
}

/// 値の中身。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Datum<W> {
    /// 一語。
    Word(W),
    /// 128 ビット。
    Vector(u128),
}

/// 128 ビットの値の 64 ビットの半分。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Half {
    /// 下位。
    Low,
    /// 上位。
    High,
}

listed! {
/// 8・16 ビットの欄。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Tiny {
    /// 8 ビット。
    B,
    /// 16 ビット。
    W,
}
}

listed! {
/// 8・16・32 ビットの欄。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Short {
    /// 8 ビット。
    B,
    /// 16 ビット。
    W,
    /// 32 ビット。
    D,
}
}

listed! {
/// 16・32 ビットの欄 (半分の幅へ詰める元)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Middle {
    /// 16 ビット。
    W,
    /// 32 ビット。
    D,
}
}

impl Tiny {
    /// # 契約
    /// - 後: 同じ幅の欄 @test(vector_nodes_mean_what_the_lane_functions_compute)
    #[must_use]
    pub const fn lane(self) -> Lane {
        match self {
            Tiny::B => Lane::B,
            Tiny::W => Lane::W,
        }
    }

    /// # 契約
    /// - 後: 倍の幅の欄 @test(vector_nodes_mean_what_the_lane_functions_compute)
    #[must_use]
    pub const fn doubled(self) -> Lane {
        match self {
            Tiny::B => Lane::W,
            Tiny::W => Lane::D,
        }
    }
}

impl Short {
    /// # 契約
    /// - 後: 同じ幅の欄 @test(vector_nodes_mean_what_the_lane_functions_compute)
    #[must_use]
    pub const fn lane(self) -> Lane {
        match self {
            Short::B => Lane::B,
            Short::W => Lane::W,
            Short::D => Lane::D,
        }
    }

    /// # 契約
    /// - 後: 倍の幅の欄 @test(vector_nodes_mean_what_the_lane_functions_compute)
    #[must_use]
    pub const fn doubled(self) -> Lane {
        match self {
            Short::B => Lane::W,
            Short::W => Lane::D,
            Short::D => Lane::Q,
        }
    }
}

impl Middle {
    /// # 契約
    /// - 後: 同じ幅の欄 @test(vector_nodes_mean_what_the_lane_functions_compute)
    #[must_use]
    pub const fn lane(self) -> Lane {
        match self {
            Middle::W => Lane::W,
            Middle::D => Lane::D,
        }
    }

    /// # 契約
    /// - 後: 半分の幅の欄 @test(vector_nodes_mean_what_the_lane_functions_compute)
    #[must_use]
    pub const fn halved(self) -> Lane {
        match self {
            Middle::W => Lane::B,
            Middle::D => Lane::W,
        }
    }
}

/// 整数を符号つきと見るか。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Sign {
    /// 符号つき。
    Signed,
    /// 符号なし。
    Unsigned,
}

/// 二つの 128 ビットの値の演算。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum VectorBin {
    /// ビットごとの積。
    And,
    /// `a & !b`。
    AndNot,
    /// ビットごとの和。
    Or,
    /// ビットごとの排他的和。
    Xor,
    /// 欄ごとの和 (桁あふれは捨てる)。
    Add(Lane),
    /// 欄ごとの差 (桁あふれは捨てる)。
    Sub(Lane),
    /// 16 ビットの欄ごとの積の下位。
    MulWord,
    /// 32 ビットの欄ごとの積の下位。
    MulDword,
    /// 64 ビットの欄ごとの積の下位。
    MulQword,
    /// 欄が等しければ全てのビットが 1、違えば 0。
    Equal(Lane),
    /// 符号つきで `a` の欄が大きければ全てのビットが 1、他は 0。
    Greater(Lane),
    /// 符号なしで `a` の欄が大きければ全てのビットが 1、他は 0。
    GreaterUnsigned(Short),
    /// 小さい方の欄。
    Min(Sign, Short),
    /// 大きい方の欄。
    Max(Sign, Short),
    /// 欄の範囲に切り詰める和。
    AddClamped(Sign, Tiny),
    /// 欄の範囲に切り詰める差。
    SubClamped(Sign, Tiny),
    /// 符号なしの平均 (`(a + b + 1) / 2`)。
    Average(Tiny),
    /// 半分の欄どうしの、倍の幅の積。
    MulLong(Sign, Half, Short),
    /// 符号つきの欄を、半分の幅の (符号つきか符号なしの) 範囲に切り詰めて詰める。`a` が下位、`b` が上位。
    Narrow(Sign, Middle),
    /// 符号つきの 16 ビットの欄の積を、隣どうしで足した 32 ビットの欄。
    MulAdd,
    /// `a` のバイトのうち、`b` のバイトの値の番号のもの (16 以上なら 0)。
    Swizzle,
}

/// 一つの 128 ビットの値の演算。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum VectorUn {
    /// ビットごとの否定。
    Not,
    /// 符号つきの絶対値 (最小値はそのまま)。
    Abs(Lane),
    /// 符号を反した値。
    Neg(Lane),
    /// バイトごとの、1 のビットの数。
    CountOnes,
    /// 半分の欄を倍の幅へ広げる。
    Extend(Sign, Half, Short),
    /// 隣どうしの欄を、倍の幅で足す。
    AddPairs(Sign, Tiny),
}

/// 128 ビットの値を作るか使う演算。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Packed {
    /// 定数 (下位と上位の 64 ビット)。
    Const([u64; 2]),
    /// 64 ビットの一語二つ (下位、上位) を並べた値。
    Join([Value; 2]),
    /// 一語の下位の欄を、全ての欄に並べた値。
    Splat(Lane, Value),
    /// 二項演算。
    Bin(VectorBin, [V128; 2]),
    /// 単項演算。
    Un(VectorUn, V128),
    /// 全ての欄を、一語の値を欄のビットの数で割った余りだけずらす。
    Shift(Shift, Lane, V128, Value),
    /// 覆いのビットが 1 の所は一つ目、0 の所は二つ目のビット。
    Pick(V128, [V128; 2]),
    /// 二つの値を並べた 32 バイトから、番号 (32 で割った余り) のバイトを選ぶ。
    Shuffle([V128; 2], [u8; 16]),
    /// 64 ビットの半分 (一語)。
    Half(V128, Half),
    /// 欄の最上位のビットを、欄の順に集めた一語。
    Mask(Lane, V128),
}

/// 簡約の結果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Folded<V> {
    /// 既にある値。
    Same(Value),
    /// 一語の定数。
    Word(u64),
    /// 演算。
    New(V),
}

/// CPU の種類ごとの、128 ビットの値の演算の型。
pub trait Lanes: Copy + Debug + Eq + Hash {
    /// 128 ビットの値がありうるか。無ければ、種類の検査をしない。
    const ANY: bool;
    /// 使う値。
    ///
    /// # 契約
    /// - 後: 使う値を決まった順に、前へ詰めて並べたもの @test(vector_nodes_mean_what_the_lane_functions_compute)
    fn operands(self) -> [Option<Value>; 3];
    /// 使う値の `at` 番目の種類。
    ///
    /// # 契約
    /// - 後: [`Lanes::operands`] の `at` 番目の種類 @test(vector_nodes_mean_what_the_lane_functions_compute)
    ///
    /// 篩型で絞らない: 位置はどの値でも (外の位置の種類は誰も使わない)
    #[flux_rs::spec(fn(Self, usize) -> Kind)]
    fn operand(self, at: usize) -> Kind;
    /// 作る値の種類。
    ///
    /// # 契約
    /// - 後: 作る値の種類 @test(vector_nodes_mean_what_the_lane_functions_compute)
    fn kind(self) -> Kind;
    /// 既にある 128 ビットの値と同じ値。
    ///
    /// # 契約
    /// - 拒む: 128 ビットの値を持たない CPU なら `None`
    /// - 後: `value` と同じ 128 ビットの値を作る演算 @test(vector_nodes_mean_what_the_lane_functions_compute)
    fn same(value: Value) -> Option<Self>;
    /// 使う値を `map` で置き換えた演算。
    ///
    /// # 契約
    /// - 後: 使う値を `map` で置き換えた演算 @test(simplify_is_equivalent_on_x64_blocks)
    #[must_use]
    fn map(self, map: impl FnMut(Value) -> Value) -> Self;
    /// 値。`get` は使う値の中身を返す。
    ///
    /// # 契約
    /// - 拒む: `get` が `None` を返すか、種類が違えば `None`
    /// - 後: 演算の値 @test(vector_nodes_mean_what_the_lane_functions_compute)
    fn apply(self, get: impl Fn(Value) -> Option<Datum<u64>>) -> Option<Datum<u64>>;
    /// 同じ値になる、より簡単な形。`packed` は 128 ビットの演算の定義、`word` は一語の定数。
    ///
    /// # 契約
    /// - 後: 同じ値になる形 @test(simplify_is_equivalent_on_x64_blocks) @test(vector_folds_keep_the_value)
    fn fold(self, packed: impl Fn(Value) -> Option<Self>, word: impl Fn(Value) -> Option<u64>) -> Folded<Self>;
    /// SMT-LIB2 の式 (一語は 64 ビット)。使う値の名前は `name` が返す。
    ///
    /// # 契約
    /// - 後: [`Lanes::apply`] と同じ値の式 @test(vector_formulas_mean_what_the_lane_functions_compute)
    fn formula(self, name: impl Fn(Value) -> String) -> String;
}

/// 128 ビットの値を持たない CPU の演算 (値が無い)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum NoVector {}

impl Lanes for NoVector {
    const ANY: bool = false;

    fn operands(self) -> [Option<Value>; 3] {
        match self {}
    }

    ///
    /// 篩型で絞らない: 値が無いので呼ばれない
    #[flux_rs::spec(fn(Self, usize) -> Kind)]
    fn operand(self, _at: usize) -> Kind {
        match self {}
    }

    fn kind(self) -> Kind {
        match self {}
    }

    fn same(_value: Value) -> Option<NoVector> {
        None
    }

    fn map(self, _map: impl FnMut(Value) -> Value) -> NoVector {
        match self {}
    }

    fn apply(self, _get: impl Fn(Value) -> Option<Datum<u64>>) -> Option<Datum<u64>> {
        match self {}
    }

    fn fold(self, _packed: impl Fn(Value) -> Option<NoVector>, _word: impl Fn(Value) -> Option<u64>) -> Folded<NoVector> {
        match self {}
    }

    fn formula(self, _name: impl Fn(Value) -> String) -> String {
        match self {}
    }
}

/// 128 ビットの値の下位と上位。
///
/// # 契約
/// - 後: (下位, 上位) の 64 ビット
///
/// 篩型で絞らない: ビットの並びはどの値でも
#[flux_rs::spec(fn(u128) -> [u64; 2])]
fn halves(value: u128) -> [u64; 2] {
    [lane(value, Lane::Q, 0), lane(value, Lane::Q, 1)]
}

/// 下位と上位の 64 ビットを並べた値。
///
/// # 契約
/// - 後: [`halves`] の逆
///
/// 篩型で絞らない: ビットの並びはどの値でも
#[flux_rs::spec(fn([u64; 2]) -> u128)]
fn joined([low, high]: [u64; 2]) -> u128 {
    u128::from(high).wrapping_shl(64) | u128::from(low)
}

/// 欄の数。
///
/// # 契約
/// - 後: 128 ビットの中の幅 `width` の欄の数 @flux
#[flux_rs::spec(fn(Lane) -> u32{v: 2 <= v && v <= 16})]
const fn count(width: Lane) -> u32 {
    match width {
        Lane::B => 16,
        Lane::W => 8,
        Lane::D => 4,
        Lane::Q => 2,
    }
}

/// 欄ごとに `each(欄の番号)` を置いた値。
///
/// # 契約
/// - 後: どの欄も `each` の値を欄の幅に切ったもの
fn build(width: Lane, each: impl Fn(u32) -> u64) -> u128 {
    let mut value = 0u128;
    for index in 0..count(width) {
        value = with_lane(value, width, index, each(index));
    }
    value
}

/// 欄 `index` を 64 ビットへ広げた値。
///
/// # 契約
/// - 後: 符号つきなら符号を広げ、符号なしなら 0 で広げた欄の値
///
/// 篩型で絞らない: ビットの並びはどの値でも (外の欄は 0)
#[flux_rs::spec(fn(Sign, u128, Lane, u32) -> u64)]
fn widened(sign: Sign, value: u128, width: Lane, index: u32) -> u64 {
    let bits = lane(value, width, index);
    match sign {
        Sign::Signed => signed(width, bits).cast_unsigned(),
        Sign::Unsigned => bits,
    }
}

/// 半分 `half` の、倍の幅の欄 `index` に当たる欄の番号。
///
/// # 契約
/// - 後: 下位なら `index`、上位なら `index` に倍の幅の欄の数を足した番号
///
/// 篩型で絞らない: 番号はどの値でも
#[flux_rs::spec(fn(Half, Lane, u32) -> u32)]
const fn within(half: Half, doubled: Lane, index: u32) -> u32 {
    match half {
        Half::Low => index,
        Half::High => index.saturating_add(count(doubled)),
    }
}

/// 全ての幅の欄。
const WIDTHS: [Lane; 4] = [Lane::B, Lane::W, Lane::D, Lane::Q];
/// 符号の見方の両方。
const SIGNS: [Sign; 2] = [Sign::Signed, Sign::Unsigned];
/// 半分の両方。
const HALVES: [Half; 2] = [Half::Low, Half::High];

impl VectorBin {
    /// 全ての演算 (欄の幅・符号・半分の組を一つずつ)。
    ///
    /// # 契約
    /// - 後: 全ての演算を一度ずつ @test(vector_nodes_mean_what_the_lane_functions_compute)
    pub fn every() -> impl Iterator<Item = VectorBin> {
        use VectorBin as B;
        let plain = [B::And, B::AndNot, B::Or, B::Xor, B::MulWord, B::MulDword, B::MulQword, B::MulAdd, B::Swizzle];
        let lanes = WIDTHS.into_iter().flat_map(|width| [B::Add(width), B::Sub(width), B::Equal(width), B::Greater(width)]);
        let short = Short::ALL.into_iter().flat_map(|width| SIGNS.map(|sign| [B::Min(sign, width), B::Max(sign, width)])).flatten();
        let above = Short::ALL.map(B::GreaterUnsigned);
        let clamped = Tiny::ALL.into_iter().flat_map(|width| SIGNS.map(|sign| [B::AddClamped(sign, width), B::SubClamped(sign, width)])).flatten();
        let average = Tiny::ALL.map(B::Average);
        let long = Short::ALL.into_iter().flat_map(|width| SIGNS.map(|sign| HALVES.map(|half| B::MulLong(sign, half, width)))).flatten();
        let narrow = Middle::ALL.into_iter().flat_map(|from| SIGNS.map(|sign| B::Narrow(sign, from)));
        plain.into_iter().chain(lanes).chain(short).chain(above).chain(clamped).chain(average).chain(long).chain(narrow)
    }

    /// 値。
    ///
    /// # 契約
    /// - 後: 演算の値 (欄ごとの計算は参照実行器の欄の関数と同じ) @test(vector_nodes_mean_what_the_lane_functions_compute) @test(sake-wasm::differential wide_vector::every_vector_operation_runs_the_same_in_wasm)
    ///
    /// 篩型で絞らない: ビットの並びはどの値でも
    #[must_use]
    #[flux_rs::spec(fn(Self, u128, u128) -> u128)]
    pub fn apply(self, a: u128, b: u128) -> u128 {
        let by = |op: Int, width: Lane| lanewise(width, a, b, |x, y| int(op, width, x, y));
        match self {
            VectorBin::And => a & b,
            VectorBin::AndNot => a & !b,
            VectorBin::Or => a | b,
            VectorBin::Xor => a ^ b,
            VectorBin::Add(width) => by(Int::Add, width),
            VectorBin::Sub(width) => by(Int::Sub, width),
            VectorBin::MulWord => by(Int::MulLow, Lane::W),
            VectorBin::MulDword => by(Int::MulLow, Lane::D),
            VectorBin::MulQword => by(Int::MulLow, Lane::Q),
            VectorBin::Equal(width) => by(Int::Equal, width),
            VectorBin::Greater(width) => by(Int::Greater, width),
            VectorBin::GreaterUnsigned(width) => lanewise(width.lane(), a, b, |x, y| if x > y { u64::MAX } else { 0 }),
            VectorBin::Min(Sign::Signed, width) => by(Int::MinSigned, width.lane()),
            VectorBin::Min(Sign::Unsigned, width) => by(Int::MinUnsigned, width.lane()),
            VectorBin::Max(Sign::Signed, width) => by(Int::MaxSigned, width.lane()),
            VectorBin::Max(Sign::Unsigned, width) => by(Int::MaxUnsigned, width.lane()),
            VectorBin::AddClamped(Sign::Signed, width) => by(Int::AddSigned, width.lane()),
            VectorBin::AddClamped(Sign::Unsigned, width) => by(Int::AddUnsigned, width.lane()),
            VectorBin::SubClamped(Sign::Signed, width) => by(Int::SubSigned, width.lane()),
            VectorBin::SubClamped(Sign::Unsigned, width) => by(Int::SubUnsigned, width.lane()),
            VectorBin::Average(width) => by(Int::Average, width.lane()),
            VectorBin::MulLong(sign, half, width) => build(width.doubled(), |index| {
                let at = within(half, width.doubled(), index);
                widened(sign, a, width.lane(), at).wrapping_mul(widened(sign, b, width.lane(), at))
            }),
            VectorBin::Narrow(sign, from) => build(from.halved(), |index| {
                let (value, at) = match index.checked_sub(count(from.lane())) {
                    None => (a, index),
                    Some(at) => (b, at),
                };
                let x = signed(from.lane(), lane(value, from.lane(), at));
                let top = 1i64.wrapping_shl(from.halved().bits());
                let (min, max) = match sign {
                    Sign::Signed => (0i64.wrapping_sub(top >> 1), (top >> 1).wrapping_sub(1)),
                    Sign::Unsigned => (0, top.wrapping_sub(1)),
                };
                x.max(min).min(max).cast_unsigned()
            }),
            VectorBin::MulAdd => build(Lane::D, |index| {
                let product = |at: u32| widened(Sign::Signed, a, Lane::W, at).wrapping_mul(widened(Sign::Signed, b, Lane::W, at));
                let first = index.wrapping_mul(2);
                product(first).wrapping_add(product(first.wrapping_add(1)))
            }),
            VectorBin::Swizzle => build(Lane::B, |index| u32::try_from(lane(b, Lane::B, index)).map_or(0, |at| lane(a, Lane::B, at))),
        }
    }
}

impl VectorUn {
    /// 全ての演算 (欄の幅・符号・半分の組を一つずつ)。
    ///
    /// # 契約
    /// - 後: 全ての演算を一度ずつ @test(vector_nodes_mean_what_the_lane_functions_compute)
    pub fn every() -> impl Iterator<Item = VectorUn> {
        use VectorUn as U;
        let lanes = WIDTHS.into_iter().flat_map(|width| [U::Abs(width), U::Neg(width)]);
        let extend = Short::ALL.into_iter().flat_map(|width| SIGNS.map(|sign| HALVES.map(|half| U::Extend(sign, half, width)))).flatten();
        let pairs = Tiny::ALL.into_iter().flat_map(|width| SIGNS.map(|sign| U::AddPairs(sign, width)));
        [U::Not, U::CountOnes].into_iter().chain(lanes).chain(extend).chain(pairs)
    }

    /// 値。
    ///
    /// # 契約
    /// - 後: 演算の値 @test(vector_nodes_mean_what_the_lane_functions_compute) @test(sake-wasm::differential wide_vector::every_vector_operation_runs_the_same_in_wasm)
    ///
    /// 篩型で絞らない: ビットの並びはどの値でも
    #[must_use]
    #[flux_rs::spec(fn(Self, u128) -> u128)]
    pub fn apply(self, a: u128) -> u128 {
        match self {
            VectorUn::Not => !a,
            VectorUn::Abs(width) => build(width, |index| signed(width, lane(a, width, index)).unsigned_abs()),
            VectorUn::Neg(width) => build(width, |index| 0u64.wrapping_sub(lane(a, width, index))),
            VectorUn::CountOnes => build(Lane::B, |index| u64::from(lane(a, Lane::B, index).count_ones())),
            VectorUn::Extend(sign, half, width) => build(width.doubled(), |index| widened(sign, a, width.lane(), within(half, width.doubled(), index))),
            VectorUn::AddPairs(sign, width) => build(width.doubled(), |index| {
                let first = index.wrapping_mul(2);
                widened(sign, a, width.lane(), first).wrapping_add(widened(sign, a, width.lane(), first.wrapping_add(1)))
            }),
        }
    }
}

/// 二つの値を並べた 32 バイトから `order` のバイトを選んだ値。
///
/// # 契約
/// - 後: バイト i は、`order[i]` を 32 で割った余りの番号のバイト (15 までは `a`、16 からは `b`)
///
/// 篩型で絞らない: ビットの並びはどの値でも
#[flux_rs::spec(fn(u128, u128, [u8; 16]) -> u128)]
fn shuffled(a: u128, b: u128, order: [u8; 16]) -> u128 {
    let bytes = order.map(|at| {
        let from = if at & 16 == 0 { a } else { b };
        from.to_le_bytes().get(usize::from(at & 15)).copied().unwrap_or(0)
    });
    u128::from_le_bytes(bytes)
}

impl Lanes for Packed {
    const ANY: bool = true;

    fn operands(self) -> [Option<Value>; 3] {
        match self {
            Packed::Const(_) => [None; 3],
            Packed::Join([low, high]) => [Some(low), Some(high), None],
            Packed::Splat(_, value) => [Some(value), None, None],
            Packed::Bin(_, [a, b]) | Packed::Shuffle([a, b], _) => [Some(a.0), Some(b.0), None],
            Packed::Un(_, a) | Packed::Half(a, _) | Packed::Mask(_, a) => [Some(a.0), None, None],
            Packed::Shift(_, _, a, by) => [Some(a.0), Some(by), None],
            Packed::Pick(mask, [a, b]) => [Some(mask.0), Some(a.0), Some(b.0)],
        }
    }

    ///
    /// 篩型で絞らない: 位置はどの値でも (外の位置の種類は誰も使わない)
    #[flux_rs::spec(fn(Self, usize) -> Kind)]
    fn operand(self, at: usize) -> Kind {
        match self {
            Packed::Const(_) | Packed::Join(_) | Packed::Splat(..) => Kind::Word,
            Packed::Shift(..) if at == 1 => Kind::Word,
            Packed::Shift(..) | Packed::Bin(..) | Packed::Un(..) | Packed::Pick(..) | Packed::Shuffle(..) | Packed::Half(..) | Packed::Mask(..) => Kind::Vector,
        }
    }

    fn kind(self) -> Kind {
        match self {
            Packed::Half(..) | Packed::Mask(..) => Kind::Word,
            Packed::Const(_) | Packed::Join(_) | Packed::Splat(..) | Packed::Shift(..) | Packed::Bin(..) | Packed::Un(..) | Packed::Pick(..) | Packed::Shuffle(..) => Kind::Vector,
        }
    }

    fn same(value: Value) -> Option<Packed> {
        Some(Packed::Bin(VectorBin::Or, [V128(value); 2]))
    }

    fn map(self, mut map: impl FnMut(Value) -> Value) -> Packed {
        match self {
            Packed::Const(bits) => Packed::Const(bits),
            Packed::Join(values) => Packed::Join(values.map(map)),
            Packed::Splat(width, value) => Packed::Splat(width, map(value)),
            Packed::Bin(op, values) => Packed::Bin(op, values.map(|value| value.map(&mut map))),
            Packed::Un(op, a) => Packed::Un(op, a.map(map)),
            Packed::Shift(op, width, a, by) => Packed::Shift(op, width, a.map(&mut map), map(by)),
            Packed::Pick(mask, values) => Packed::Pick(mask.map(&mut map), values.map(|value| value.map(&mut map))),
            Packed::Shuffle(values, order) => Packed::Shuffle(values.map(|value| value.map(&mut map)), order),
            Packed::Half(a, half) => Packed::Half(a.map(map), half),
            Packed::Mask(width, a) => Packed::Mask(width, a.map(map)),
        }
    }

    fn apply(self, get: impl Fn(Value) -> Option<Datum<u64>>) -> Option<Datum<u64>> {
        let word = |value: Value| match get(value)? {
            Datum::Word(word) => Some(word),
            Datum::Vector(_) => None,
        };
        let vector = |value: V128| match get(value.0)? {
            Datum::Vector(vector) => Some(vector),
            Datum::Word(_) => None,
        };
        Some(match self {
            Packed::Const(bits) => Datum::Vector(joined(bits)),
            Packed::Join([low, high]) => Datum::Vector(joined([word(low)?, word(high)?])),
            Packed::Splat(width, value) => {
                let value = word(value)?;
                Datum::Vector(build(width, |_| value))
            }
            Packed::Bin(op, [a, b]) => Datum::Vector(op.apply(vector(a)?, vector(b)?)),
            Packed::Un(op, a) => Datum::Vector(op.apply(vector(a)?)),
            Packed::Shift(op, width, a, by) => {
                let by = word(by)? & u64::from(width.bits().wrapping_sub(1));
                let a = vector(a)?;
                Datum::Vector(lanewise(width, a, 0, |x, _| shift(op, width, x, by)))
            }
            Packed::Pick(mask, [a, b]) => {
                let mask = vector(mask)?;
                Datum::Vector((vector(a)? & mask) | (vector(b)? & !mask))
            }
            Packed::Shuffle([a, b], order) => Datum::Vector(shuffled(vector(a)?, vector(b)?, order)),
            Packed::Half(a, half) => {
                let [low, high] = halves(vector(a)?);
                Datum::Word(match half {
                    Half::Low => low,
                    Half::High => high,
                })
            }
            Packed::Mask(width, a) => Datum::Word(u64::from(move_mask(width, vector(a)?))),
        })
    }

    fn fold(self, packed: impl Fn(Value) -> Option<Packed>, word: impl Fn(Value) -> Option<u64>) -> Folded<Packed> {
        let constant = |value: V128| match packed(value.0) {
            Some(Packed::Const(bits)) => Some(bits),
            Some(_) | None => None,
        };
        // 使う値が全て定数なら畳む。
        let known = |value: Value| word(value).map(Datum::Word).or_else(|| constant(V128(value)).map(|bits| Datum::Vector(joined(bits))));
        match self.apply(known) {
            Some(Datum::Word(value)) => return Folded::Word(value),
            Some(Datum::Vector(value)) => return Folded::New(Packed::Const(halves(value))),
            None => {}
        }
        let zero = |value: V128| constant(value) == Some([0, 0]);
        let ones = |value: V128| constant(value) == Some([u64::MAX; 2]);
        match self {
            Packed::Half(a, half) => match (packed(a.0), half) {
                (Some(Packed::Join([low, _])), Half::Low) => Folded::Same(low),
                (Some(Packed::Join([_, high])), Half::High) => Folded::Same(high),
                (Some(_) | None, _) => Folded::New(self),
            },
            Packed::Join([low, high]) => match (packed(low), packed(high)) {
                (Some(Packed::Half(a, Half::Low)), Some(Packed::Half(b, Half::High))) if a == b => Folded::Same(a.0),
                (Some(_) | None, _) => Folded::New(self),
            },
            Packed::Bin(VectorBin::Xor | VectorBin::Sub(_) | VectorBin::AndNot, [a, b]) if a == b => Folded::New(Packed::Const([0, 0])),
            Packed::Bin(VectorBin::Equal(_), [a, b]) if a == b => Folded::New(Packed::Const([u64::MAX; 2])),
            Packed::Bin(VectorBin::And | VectorBin::Or, [a, b]) if a == b => Folded::Same(a.0),
            Packed::Bin(VectorBin::Xor | VectorBin::Or | VectorBin::Add(_) | VectorBin::Sub(_) | VectorBin::AndNot, [a, b]) if zero(b) => Folded::Same(a.0),
            Packed::Bin(VectorBin::Xor | VectorBin::Or | VectorBin::Add(_), [a, b]) if zero(a) => Folded::Same(b.0),
            Packed::Bin(VectorBin::And, [a, b]) if ones(b) => Folded::Same(a.0),
            Packed::Bin(VectorBin::And, [a, b]) if ones(a) => Folded::Same(b.0),
            Packed::Bin(VectorBin::Xor, [a, b]) if ones(b) => Folded::New(Packed::Un(VectorUn::Not, a)),
            Packed::Pick(_, [a, b]) if a == b => Folded::Same(a.0),
            Packed::Const(_) | Packed::Splat(..) | Packed::Bin(..) | Packed::Un(..) | Packed::Shift(..) | Packed::Pick(..) | Packed::Shuffle(..) | Packed::Mask(..) => Folded::New(self),
        }
    }

    fn formula(self, name: impl Fn(Value) -> String) -> String {
        crate::smt::vector::formula(self, name)
    }
}
