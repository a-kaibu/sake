//! 128 ビットの値 (v128) の演算。
//!
//! 一語の値と同じ番号の表に [`Node::Packed`](super::Node::Packed) として置き、番号の種類 ([`Kind`]) を
//! [`Block::well_formed`](super::Block::well_formed) が確かめる。使う側の型は [`V128`] で、一語の値と取り違えない。
//! どの演算も Wasm の SIMD の一つか数個の命令で書ける。128 ビットの値を持たない CPU の演算の型は、値の無い [`NoVector`]。

use alloc::string::String;
use alloc::vec::Vec;
use core::convert::Infallible;
use core::fmt::Debug;
use core::hash::Hash;

use sake_cpu::ieee::{IntWidth, Size};
use sake_cpu::inst::sse::{Lane, Shift};
use sake_cpu::sse::lanes::{lane, lanewise, move_mask, shift};

use super::Value;

mod float;
mod ops;
pub use self::float::{Change, FloatBin, FloatUn, NAN32, NAN64, Order, Toward, from_word, lane_of, to_word};
pub use self::ops::{Half, Middle, Short, Sign, Tiny, VectorBin, VectorUn};
use self::float::SIZES;
use self::ops::{WIDTHS, build};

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
    /// 一語の整数を丸めた浮動小数点を、全ての欄に並べた値。
    FromWord(Sign, Size, Value),
    /// 最下位の浮動小数点の欄を 0 の方へ丸めた一語の整数。範囲の外は近い方の端、NaN は 0。
    ToWord(Sign, Size, V128),
    /// 最下位の浮動小数点の欄の順序の問いの答え (一語の 0 か 1)。
    Test(Order, Size, [V128; 2]),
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
    ///
    /// 篩型で絞らない: 値の番号はどれでも (使う値を並べるだけ)
    #[flux_rs::spec(fn(Self) -> [Option<Value>; 3])]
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
    ///
    /// 篩型で絞らない: ビットの並びはどの値でも
    #[flux_rs::spec(fn<G>(Self, G) -> Option<Datum<u64>>)]
    fn apply<G: Fn(Value) -> Option<Datum<u64>>>(self, get: G) -> Option<Datum<u64>>;
    /// 同じ値になる、より簡単な形。`packed` は 128 ビットの演算の定義、`word` は一語の定数。
    ///
    /// # 契約
    /// - 後: 同じ値になる形 @test(simplify_is_equivalent_on_x64_blocks) @test(vector_folds_keep_the_value)
    ///
    /// 篩型で絞らない: ビットの並びはどの値でも
    #[flux_rs::spec(fn<P, W>(Self, P, W) -> Folded<Self>)]
    fn fold<P: Fn(Value) -> Option<Self>, W: Fn(Value) -> Option<u64>>(self, packed: P, word: W) -> Folded<Self>;
    /// SMT-LIB2 の式 (一語は 64 ビット)。使う値の名前は `name` が返す。
    ///
    /// # 契約
    /// - 後: [`Lanes::apply`] と同じ値の式 @test(vector_formulas_mean_what_the_lane_functions_compute)
    fn formula(self, name: impl Fn(Value) -> String) -> String;
}

/// 128 ビットの値を持たない CPU の演算 (値が無い)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct NoVector(pub Infallible);

impl Lanes for NoVector {
    const ANY: bool = false;

    ///
    /// 篩型で絞らない: 値の番号はどれでも (使う値を並べるだけ)
    #[flux_rs::spec(fn(Self) -> [Option<Value>; 3])]
    fn operands(self) -> [Option<Value>; 3] {
        match self.0 {}
    }

    ///
    /// 篩型で絞らない: 値が無いので呼ばれない
    #[flux_rs::spec(fn(Self, usize) -> Kind)]
    fn operand(self, _at: usize) -> Kind {
        match self.0 {}
    }

    fn kind(self) -> Kind {
        match self.0 {}
    }

    fn same(_value: Value) -> Option<NoVector> {
        None
    }

    fn map(self, _map: impl FnMut(Value) -> Value) -> NoVector {
        match self.0 {}
    }

    ///
    /// 篩型で絞らない: ビットの並びはどの値でも
    #[flux_rs::spec(fn<G>(Self, G) -> Option<Datum<u64>>)]
    fn apply<G: Fn(Value) -> Option<Datum<u64>>>(self, _get: G) -> Option<Datum<u64>> {
        match self.0 {}
    }

    ///
    /// 篩型で絞らない: ビットの並びはどの値でも
    #[flux_rs::spec(fn<P, W>(Self, P, W) -> Folded<Self>)]
    fn fold<P: Fn(Value) -> Option<NoVector>, W: Fn(Value) -> Option<u64>>(self, _packed: P, _word: W) -> Folded<NoVector> {
        match self.0 {}
    }

    fn formula(self, _name: impl Fn(Value) -> String) -> String {
        match self.0 {}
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

/// 全てのビットが 0 の値 (下位、上位)。
const ZERO: [u64; 2] = [0, 0];
/// 全てのビットが 1 の値 (下位、上位)。
const ONES: [u64; 2] = [u64::MAX; 2];

impl VectorBin {
    /// 引数 `a`・`b` が同じ値か、片方が 0 か全てのビットが 1 の定数 (`known`) のときの、より簡単な形。
    ///
    /// # 契約
    /// - 拒む: 簡単な形が無ければ `None`
    /// - 後: 演算と同じ値になる形 @test(vector_folds_keep_the_value)
    ///
    /// 篩型で絞らない: ビットの並びはどの値でも
    #[flux_rs::spec(fn(Self, [V128; 2], [Option<[u64; 2]>; 2]) -> Option<Folded<Packed>>)]
    fn settled(self, [a, b]: [V128; 2], [left, right]: [Option<[u64; 2]>; 2]) -> Option<Folded<Packed>> {
        let same = a == b;
        let (keeps_a, keeps_b, constant) = match self {
            VectorBin::And => (same || right == Some(ONES), left == Some(ONES), None),
            VectorBin::Or => (same || right == Some(ZERO), left == Some(ZERO), None),
            VectorBin::Xor => (right == Some(ZERO), left == Some(ZERO), Some(ZERO)),
            VectorBin::Add(_) => (right == Some(ZERO), left == Some(ZERO), None),
            VectorBin::Sub(_) | VectorBin::AndNot => (right == Some(ZERO), false, Some(ZERO)),
            VectorBin::Equal(_) => (false, false, Some(ONES)),
            VectorBin::MulWord | VectorBin::MulDword | VectorBin::MulQword | VectorBin::Greater(_) | VectorBin::GreaterUnsigned(_) | VectorBin::Min(..) | VectorBin::Max(..) | VectorBin::AddClamped(..) | VectorBin::SubClamped(..)
            | VectorBin::Average(_) | VectorBin::MulLong(..) | VectorBin::Narrow(..) | VectorBin::MulAdd | VectorBin::Swizzle | VectorBin::Float(..) => (false, false, None),
        };
        if same && let Some(bits) = constant {
            return Some(Folded::New(Packed::Const(bits)));
        }
        if keeps_a {
            return Some(Folded::Same(a.0));
        }
        if keeps_b {
            return Some(Folded::Same(b.0));
        }
        (self == VectorBin::Xor && right == Some(ONES)).then_some(Folded::New(Packed::Un(VectorUn::Not, a)))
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

impl Packed {
    /// 全ての演算 (欄の幅・符号・半分・シフトの組を一つずつ)。128 ビットの `vectors` と一語の `words` を使い、並べ替えの番号は `order`、
    /// 定数は `bits`。
    ///
    /// # 契約
    /// - 後: 全ての演算を一度ずつ @test(vector_nodes_mean_what_the_lane_functions_compute) @test(sake-wasm::differential wide_vector::every_vector_operation_runs_the_same_in_wasm)
    ///
    /// 篩型で絞らない: 番号と定数はどの値でも
    #[must_use]
    #[flux_rs::spec(fn([V128; 3], [Value; 2], [u8; 16], [u64; 2]) -> Vec<Packed>)]
    pub fn every([a, b, c]: [V128; 3], [x, y]: [Value; 2], order: [u8; 16], bits: [u64; 2]) -> Vec<Packed> {
        let mut all = Vec::new();
        for op in VectorBin::every() {
            all.push(Packed::Bin(op, [a, b]));
        }
        for op in VectorUn::every() {
            all.push(Packed::Un(op, a));
        }
        for width in WIDTHS {
            all.extend([Packed::Splat(width, x), Packed::Mask(width, a)]);
            all.extend([Shift::Left, Shift::Right, Shift::Arithmetic].map(|op| Packed::Shift(op, width, a, y)));
        }
        for size in SIZES {
            for sign in [Sign::Signed, Sign::Unsigned] {
                all.extend([Packed::FromWord(sign, size, x), Packed::ToWord(sign, size, a)]);
            }
            all.extend(Order::ALL.map(|order| Packed::Test(order, size, [a, b])));
        }
        all.extend([Packed::Const(bits), Packed::Join([x, y]), Packed::Half(a, Half::Low), Packed::Half(a, Half::High), Packed::Pick(b, [a, c]), Packed::Shuffle([a, b], order)]);
        all
    }
}

impl Packed {
    /// 浮動小数点の演算か。
    ///
    /// # 契約
    /// - 後: 浮動小数点の値を作るか読む演算なら真 @test(vector_folds_keep_the_value)
    #[must_use]
    pub const fn floats(self) -> bool {
        match self {
            Packed::Bin(op, _) => matches!(op, VectorBin::Float(..)),
            Packed::Un(op, _) => matches!(op, VectorUn::Float(..) | VectorUn::Change(_)),
            Packed::FromWord(..) | Packed::ToWord(..) | Packed::Test(..) => true,
            Packed::Const(_) | Packed::Join(_) | Packed::Splat(..) | Packed::Shift(..) | Packed::Pick(..) | Packed::Shuffle(..) | Packed::Half(..) | Packed::Mask(..) => false,
        }
    }
}

impl Lanes for Packed {
    const ANY: bool = true;

    ///
    /// 篩型で絞らない: 値の番号はどれでも (使う値を並べるだけ)
    #[flux_rs::spec(fn(Self) -> [Option<Value>; 3])]
    fn operands(self) -> [Option<Value>; 3] {
        match self {
            Packed::Const(_) => [None; 3],
            Packed::Join([low, high]) => [Some(low), Some(high), None],
            Packed::Splat(_, value) | Packed::FromWord(_, _, value) => [Some(value), None, None],
            Packed::Bin(_, [a, b]) | Packed::Shuffle([a, b], _) | Packed::Test(_, _, [a, b]) => [Some(a.0), Some(b.0), None],
            Packed::Un(_, a) | Packed::Half(a, _) | Packed::Mask(_, a) | Packed::ToWord(_, _, a) => [Some(a.0), None, None],
            Packed::Shift(_, _, a, by) => [Some(a.0), Some(by), None],
            Packed::Pick(mask, [a, b]) => [Some(mask.0), Some(a.0), Some(b.0)],
        }
    }

    ///
    /// 篩型で絞らない: 位置はどの値でも (外の位置の種類は誰も使わない)
    #[flux_rs::spec(fn(Self, usize) -> Kind)]
    fn operand(self, at: usize) -> Kind {
        match self {
            Packed::Const(_) | Packed::Join(_) | Packed::Splat(..) | Packed::FromWord(..) => Kind::Word,
            Packed::Shift(..) if at == 1 => Kind::Word,
            Packed::Shift(..) | Packed::Bin(..) | Packed::Un(..) | Packed::Pick(..) | Packed::Shuffle(..) | Packed::Half(..) | Packed::Mask(..) | Packed::ToWord(..) | Packed::Test(..) => Kind::Vector,
        }
    }

    fn kind(self) -> Kind {
        match self {
            Packed::Half(..) | Packed::Mask(..) | Packed::ToWord(..) | Packed::Test(..) => Kind::Word,
            Packed::Const(_) | Packed::Join(_) | Packed::Splat(..) | Packed::Shift(..) | Packed::Bin(..) | Packed::Un(..) | Packed::Pick(..) | Packed::Shuffle(..) | Packed::FromWord(..) => Kind::Vector,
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
            Packed::FromWord(sign, size, value) => Packed::FromWord(sign, size, map(value)),
            Packed::ToWord(sign, size, a) => Packed::ToWord(sign, size, a.map(map)),
            Packed::Test(order, size, values) => Packed::Test(order, size, values.map(|value| value.map(&mut map))),
        }
    }

    ///
    /// 篩型で絞らない: ビットの並びはどの値でも
    #[flux_rs::spec(fn<G>(Self, G) -> Option<Datum<u64>>)]
    fn apply<G: Fn(Value) -> Option<Datum<u64>>>(self, get: G) -> Option<Datum<u64>> {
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
            Packed::FromWord(sign, size, value) => {
                let value = from_word(sign, size, word(value)?);
                Datum::Vector(build(lane_of(size), |_| value))
            }
            Packed::ToWord(sign, size, a) => Datum::Word(to_word(sign, size, IntWidth::Qword, lane(vector(a)?, lane_of(size), 0))),
            Packed::Test(order, size, [a, b]) => {
                let low = |value: u128| lane(value, lane_of(size), 0);
                Datum::Word(u64::from(order.holds(size, low(vector(a)?), low(vector(b)?))))
            }
        })
    }

    ///
    /// 篩型で絞らない: ビットの並びはどの値でも
    #[flux_rs::spec(fn<P, W>(Self, P, W) -> Folded<Self>)]
    fn fold<P: Fn(Value) -> Option<Packed>, W: Fn(Value) -> Option<u64>>(self, packed: P, word: W) -> Folded<Packed> {
        let constant = |value: V128| match packed(value.0) {
            Some(Packed::Const(bits)) => Some(bits),
            Some(_) | None => None,
        };
        // 浮動小数点の演算は、中身を使わない (同値の証明が中身を知らないので、定数も畳まない)。
        if self.floats() {
            return Folded::New(self);
        }
        // 使う値が全て定数なら畳む。
        let known = |value: Value| word(value).map(Datum::Word).or_else(|| constant(V128(value)).map(|bits| Datum::Vector(joined(bits))));
        match self.apply(known) {
            Some(Datum::Word(value)) => return Folded::Word(value),
            Some(Datum::Vector(value)) => return Folded::New(Packed::Const(halves(value))),
            None => {}
        }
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
            Packed::Bin(op, [a, b]) => match op.settled([a, b], [constant(a), constant(b)]) {
                Some(settled) => settled,
                None => Folded::New(self),
            },
            Packed::Pick(_, [a, b]) => if a == b { Folded::Same(a.0) } else { Folded::New(self) },
            Packed::Const(_) | Packed::Splat(..) | Packed::Un(..) | Packed::Shift(..) | Packed::Shuffle(..) | Packed::Mask(..) | Packed::FromWord(..) | Packed::ToWord(..) | Packed::Test(..) => Folded::New(self),
        }
    }

    fn formula(self, name: impl Fn(Value) -> String) -> String {
        crate::smt::vector::formula(self, name)
    }
}
