//! ベクトルの演算を持つ命令系の値 Packed と、その定数畳み込み。

use sake_arm64::fp::{Control, Env, Precision, Status, multiply_add};
use sake_isa::Operands;
use alloc::string::String;
use alloc::vec::Vec;
use core::fmt::Debug;
use core::hash::Hash;
use sake_cpu::ieee::{IntWidth, Size};
use sake_cpu::inst::sse::{Lane, Shift};
use sake_cpu::sse::lanes::{lane, lanewise, move_mask, shift};
use sake_num::{Absent, OrAbsent as _};
use crate::ir::Value;
use super::float::SIZES;
use super::ops::{WIDTHS, build};
use super::{Datum, Folded, Half, Kind, Lanes, Order, Sign, V128, VectorBin, VectorUn, from_word, lane_of, to_word};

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
    /// 欄ごとの、一度だけ丸める積和 `a × b + c` ([`super::super::super::Rounding::Fused`] の実行器だけが持ち上げに使う)。NaN の答えの
    /// ビットは決まらないので、持ち上げは NaN の欄があれば抜ける。
    Fused(Size, [V128; 3]),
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

/// 128 ビットの値の下位と上位。
pub(super) fn halves(value: u128) -> [u64; 2] {
    [lane(value, Lane::Q, 0), lane(value, Lane::Q, 1)]
}

/// 下位と上位の 64 ビットを並べた値。
pub(super) fn joined([low, high]: [u64; 2]) -> u128 {
    u128::from(high).wrapping_shl(64) | u128::from(low)
}

/// 欄ごとの積和の答え。参照実行器の軟らかい浮動小数点で求める。NaN の欄は、他の浮動小数点の演算の評価と同じ決まった NaN (FPCR.DN)。
fn fused(size: Size, [a, b, c]: [u128; 3]) -> u128 {
    let precision = match size {
        Size::Single => Precision::Single,
        Size::Double => Precision::Double,
    };
    build(lane_of(size), |at| {
        let [a, b, c] = [a, b, c].map(|value| lane(value, lane_of(size), at));
        multiply_add(precision, c, Operands { a, b }, &mut Env { control: Control::from_register(1 << 25), status: Status::from_register(0) })
    })
}

/// 全てのビットが 0 の値 (下位、上位)。
pub(super) const ZERO: [u64; 2] = [0, 0];

/// 全てのビットが 1 の値 (下位、上位)。
pub(super) const ONES: [u64; 2] = [u64::MAX; 2];

impl VectorBin {
    /// 引数 `a`・`b` が同じ値か、片方が 0 か全てのビットが 1 の定数 (`known`) のときの、より簡単な形。
    ///
    /// # 契約
    /// - 拒む: 簡単な形が無ければ `None`
    /// - 後: 演算と同じ値になる形 @test(vector_folds_keep_the_value)
    pub(super) fn settled(self, [a, b]: [V128; 2], [left, right]: [Option<[u64; 2]>; 2]) -> Option<Folded<Packed>> {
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
pub(super) fn shuffled(a: u128, b: u128, order: [u8; 16]) -> u128 {
    let bytes = order.map(|at| {
        let from = if at & 16 == 0 { a } else { b };
        from.to_le_bytes().get(usize::from(at & 15)).copied().absent(Absent::PastEnd, 0)
    });
    u128::from_le_bytes(bytes)
}

impl Packed {
    /// 全ての演算 (欄の幅・符号・半分・シフトの組を一つずつ)。128 ビットの `vectors` と一語の `words` を使い、並べ替えの番号は `order`、
    /// 定数は `bits`。
    ///
    /// # 契約
    /// - 後: 全ての演算を一度ずつ @test(vector_nodes_mean_what_the_lane_functions_compute) @test(sake-wasm::differential wide_vector::every_vector_operation_runs_the_same_in_wasm)
    #[must_use]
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
            all.push(Packed::Fused(size, [a, b, c]));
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
            Packed::FromWord(..) | Packed::ToWord(..) | Packed::Test(..) | Packed::Fused(..) => true,
            Packed::Const(_) | Packed::Join(_) | Packed::Splat(..) | Packed::Shift(..) | Packed::Pick(..) | Packed::Shuffle(..) | Packed::Half(..) | Packed::Mask(..) => false,
        }
    }
}

impl Lanes for Packed {
    const ANY: bool = true;

    fn operands(self) -> [Option<Value>; 3] {
        match self {
            Packed::Const(_) => [None; 3],
            Packed::Join([low, high]) => [Some(low), Some(high), None],
            Packed::Splat(_, value) | Packed::FromWord(_, _, value) => [Some(value), None, None],
            Packed::Bin(_, [a, b]) | Packed::Shuffle([a, b], _) | Packed::Test(_, _, [a, b]) => [Some(a.0), Some(b.0), None],
            Packed::Fused(_, [a, b, c]) => [Some(a.0), Some(b.0), Some(c.0)],
            Packed::Un(_, a) | Packed::Half(a, _) | Packed::Mask(_, a) | Packed::ToWord(_, _, a) => [Some(a.0), None, None],
            Packed::Shift(_, _, a, by) => [Some(a.0), Some(by), None],
            Packed::Pick(mask, [a, b]) => [Some(mask.0), Some(a.0), Some(b.0)],
        }
    }

    fn operand(self, at: usize) -> Kind {
        match self {
            Packed::Const(_) | Packed::Join(_) | Packed::Splat(..) | Packed::FromWord(..) => Kind::Word,
            Packed::Shift(..) if at == 1 => Kind::Word,
            Packed::Shift(..) | Packed::Bin(..) | Packed::Un(..) | Packed::Fused(..) | Packed::Pick(..) | Packed::Shuffle(..) | Packed::Half(..) | Packed::Mask(..) | Packed::ToWord(..) | Packed::Test(..) => Kind::Vector,
        }
    }

    fn kind(self) -> Kind {
        match self {
            Packed::Half(..) | Packed::Mask(..) | Packed::ToWord(..) | Packed::Test(..) => Kind::Word,
            Packed::Const(_) | Packed::Join(_) | Packed::Splat(..) | Packed::Shift(..) | Packed::Bin(..) | Packed::Un(..) | Packed::Fused(..) | Packed::Pick(..) | Packed::Shuffle(..) | Packed::FromWord(..) => Kind::Vector,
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
            Packed::Fused(size, values) => Packed::Fused(size, values.map(|value| value.map(&mut map))),
        }
    }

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
            Packed::Bin(op, [a, b]) => Datum::Vector(op.apply(Operands { a: vector(a)?, b: vector(b)? })),
            Packed::Un(op, a) => Datum::Vector(op.apply(vector(a)?)),
            Packed::Fused(size, [a, b, c]) => Datum::Vector(fused(size, [vector(a)?, vector(b)?, vector(c)?])),
            Packed::Shift(op, width, a, by) => {
                let by = word(by)? & u64::from(width.bits().wrapping_sub(1));
                let a = vector(a)?;
                Datum::Vector(lanewise(width, Operands { a, b: 0 }, |x, _| shift(op, width, x, sake_cpu::alu::Turns(by))))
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
                Datum::Word(u64::from(order.holds(size, Operands { a: low(vector(a)?), b: low(vector(b)?) })))
            }
        })
    }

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
            Packed::Bin(op, [a, b]) => op.settled([a, b], [constant(a), constant(b)]).absent(Absent::Declined, Folded::New(self)),
            Packed::Pick(_, [a, b]) => if a == b { Folded::Same(a.0) } else { Folded::New(self) },
            Packed::Const(_) | Packed::Splat(..) | Packed::Un(..) | Packed::Fused(..) | Packed::Shift(..) | Packed::Shuffle(..) | Packed::Mask(..) | Packed::FromWord(..) | Packed::ToWord(..) | Packed::Test(..) => Folded::New(self),
        }
    }

    fn formula(self, name: impl Fn(Value) -> String) -> String {
        crate::smt::vector::formula(self, name)
    }
}
