//! 128 ビットの値の、値だけで決まる演算: 欄の幅・符号・半分の種類と、二項・単項の演算の値。

use sake_cpu::inst::sse::{Int, Lane};
use super::float::{Change, FloatBin, FloatUn, SIZES, lane_of};
use sake_cpu::ieee::Size;
use sake_cpu::sse::lanes::{count, int, lane, lanewise, signed, with_lane};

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
    /// 浮動小数点の欄ごとの演算。
    Float(FloatBin, Size),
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
    /// 浮動小数点の欄ごとの演算。
    Float(FloatUn, Size),
    /// 欄の種類の変換。
    Change(Change),
}

/// 欄ごとに `each(欄の番号)` を置いた値。
///
/// # 契約
/// - 後: どの欄も `each` の値を欄の幅に切ったもの
///
/// 篩型で絞らない: ビットの並びはどの値でも
#[flux_rs::spec(fn<F>(Lane, F) -> u128)]
pub(super) fn build<F: Fn(u32) -> u64>(width: Lane, each: F) -> u128 {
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
pub(super) const WIDTHS: [Lane; 4] = [Lane::B, Lane::W, Lane::D, Lane::Q];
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
        let float = FloatBin::every().flat_map(|op| SIZES.map(|size| B::Float(op, size)));
        plain.into_iter().chain(lanes).chain(short).chain(above).chain(clamped).chain(average).chain(long).chain(narrow).chain(float)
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
            VectorBin::Float(op, size) => lanewise(lane_of(size), a, b, |x, y| op.apply(size, x, y)),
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
        let float = FloatUn::every().flat_map(|op| SIZES.map(|size| U::Float(op, size)));
        [U::Not, U::CountOnes].into_iter().chain(lanes).chain(extend).chain(pairs).chain(float).chain(Change::every().map(U::Change))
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
            VectorUn::Float(op, size) => lanewise(lane_of(size), a, 0, |x, _| op.apply(size, x)),
            VectorUn::Change(change) => change.apply(a),
            VectorUn::AddPairs(sign, width) => build(width.doubled(), |index| {
                let first = index.wrapping_mul(2);
                widened(sign, a, width.lane(), first).wrapping_add(widened(sign, a, width.lane(), first.wrapping_add(1)))
            }),
        }
    }
}
