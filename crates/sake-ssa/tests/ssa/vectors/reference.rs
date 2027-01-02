//! 要素ごとに書き下した、ベクトルの演算の正しい答え。

use sake_isa::Sign;
use sake_cpu::ieee::Size;
use sake_ssa::ir::vector::{Change, FloatBin, FloatUn, Half, Order, Toward, VectorBin, VectorUn};
use sake_ssa::ir::Value;

pub(super) fn at(index: usize) -> Value {
    Value(u32::try_from(index).unwrap())
}

/// 幅 `bits` の欄の列 (下から)。
pub(super) fn cut(value: u128, bits: u32) -> Vec<i128> {
    (0..128u32.strict_div(bits)).map(|k| (value >> k.strict_mul(bits) & (1u128 << bits).strict_sub(1)).cast_signed()).collect()
}

/// 欄の列を、欄の幅で割った余りにして並べた値。
pub(super) fn glue(lanes: &[i128], bits: u32) -> u128 {
    assert_eq!(lanes.len(), usize::try_from(128u32.strict_div(bits)).unwrap());
    lanes.iter().rev().fold(0, |value, lane| value << bits | lane.rem_euclid(1i128 << bits).cast_unsigned())
}

pub(super) fn as_signed(lane: i128, bits: u32) -> i128 {
    if lane >> bits.strict_sub(1) & 1 == 1 { lane.strict_sub(1i128 << bits) } else { lane }
}

/// 欄を、符号の見方どおりの整数にした列。
pub(super) fn seen(value: u128, bits: u32, sign: Sign) -> Vec<i128> {
    cut(value, bits).into_iter().map(|lane| if sign == Sign::Signed { as_signed(lane, bits) } else { lane }).collect()
}

/// 幅 `bits` の `sign` の整数の範囲に切り詰めた値。
pub(super) fn clamp(value: i128, bits: u32, sign: Sign) -> i128 {
    let top = 1i128 << bits;
    match sign {
        Sign::Signed => value.clamp((top / 2).strict_neg(), (top / 2).strict_sub(1)),
        Sign::Unsigned => value.clamp(0, top.strict_sub(1)),
    }
}

/// 半分の欄。
pub(super) fn half_of(lanes: &[i128], half: Half) -> &[i128] {
    let (low, high) = lanes.split_at(lanes.len() / 2);
    match half {
        Half::Low => low,
        Half::High => high,
    }
}

/// 倍精度の欄 (下から)。
pub(super) fn doubles(value: u128) -> Vec<f64> {
    cut(value, 64).into_iter().map(|lane| f64::from_bits(u64::try_from(lane).unwrap())).collect()
}

/// 単精度の欄 (下から)。
pub(super) fn singles(value: u128) -> Vec<f32> {
    cut(value, 32).into_iter().map(|lane| f32::from_bits(u32::try_from(lane).unwrap())).collect()
}

/// 計算の結果のビット (NaN は決まった NaN)。
pub(super) fn double_bits(x: f64) -> i128 {
    i128::from(if x.is_nan() { sake_ssa::ir::vector::NAN64 } else { x.to_bits() })
}

pub(super) fn single_bits(x: f32) -> i128 {
    if x.is_nan() { i128::from(sake_ssa::ir::vector::NAN32) } else { i128::from(x.to_bits()) }
}

/// 順序の問いの定義。
pub(super) fn asked<F: PartialOrd>(order: Order, x: F, y: F) -> bool {
    match order {
        Order::Equal => x == y,
        Order::NotEqual => x != y,
        Order::Less => x < y,
        Order::LessEqual => x <= y,
    }
}

/// ホストの浮動小数点の計算で書いた定義。
macro_rules! host {
    ($bin:ident, $un:ident, $float:ty, $lanes:ident, $bits:ident, $width:literal) => {
        fn $bin(op: FloatBin, a: u128, b: u128) -> u128 {
            let lanes: Vec<i128> = $lanes(a)
                .into_iter()
                .zip($lanes(b))
                .map(|(x, y)| match op {
                    FloatBin::Add => $bits(x + y),
                    FloatBin::Sub => $bits(x - y),
                    FloatBin::Mul => $bits(x * y),
                    FloatBin::Div => $bits(x / y),
                    FloatBin::Least => i128::from(if y < x { y } else { x }.to_bits()),
                    FloatBin::Most => i128::from(if x < y { y } else { x }.to_bits()),
                    FloatBin::Compare(order) => if asked(order, x, y) { -1 } else { 0 },
                })
                .collect();
            glue(&lanes, $width)
        }

        fn $un(op: FloatUn, a: u128) -> u128 {
            let lanes: Vec<i128> = $lanes(a)
                .into_iter()
                .map(|x: $float| match op {
                    FloatUn::Abs => i128::from(x.abs().to_bits()),
                    FloatUn::Neg => i128::from((-x).to_bits()),
                    FloatUn::Sqrt => $bits(x.sqrt()),
                    FloatUn::Round(Toward::Nearest) => $bits(x.round_ties_even()),
                    FloatUn::Round(Toward::Zero) => $bits(x.trunc()),
                    FloatUn::Round(Toward::Down) => $bits(x.floor()),
                    FloatUn::Round(Toward::Up) => $bits(x.ceil()),
                })
                .collect();
            glue(&lanes, $width)
        }
    };
}

host!(double_bin, double_un, f64, doubles, double_bits, 64);

host!(single_bin, single_un, f32, singles, single_bits, 32);

/// 整数に最も近い (同じ近さなら偶数の) 倍精度の値の定義。標準ライブラリの十進の読み取りは、正しく丸める。
pub(super) fn nearest_double(x: i128) -> i128 {
    double_bits(x.to_string().parse().unwrap())
}

/// 整数に最も近い単精度の値の定義。
pub(super) fn nearest_single(x: i128) -> i128 {
    single_bits(x.to_string().parse().unwrap())
}

/// 0 の方へ丸めて、`bits` ビットの整数の範囲の近い方の端に収めた値の定義 (NaN は 0)。小数点以下を捨てた十進の表示は正確。
pub(super) fn whole(x: f64, sign: Sign, bits: u32) -> i128 {
    if x.is_nan() {
        return 0;
    }
    clamp(format!("{:.0}", x.trunc()).parse().unwrap_or(if x < 0.0 { i128::MIN } else { i128::MAX }), bits, sign)
}

/// 変換の定義。
pub(super) fn changed(op: Change, a: u128) -> u128 {
    let ints = |sign| seen(a, 32, sign).into_iter();
    let low = |lanes: [i128; 2]| glue(&[lanes[0], lanes[1], 0, 0], 32);
    let (one, two) = (singles(a), doubles(a));
    match op {
        Change::Promote => glue(&[double_bits(f64::from(one[0])), double_bits(f64::from(one[1]))], 64),
        // 倍精度の値は、どれも小数点以下 1074 桁までの十進で正確に書ける。
        Change::Demote => low([0, 1].map(|at| single_bits(format!("{:.1074}", two[at]).parse().unwrap()))),
        Change::FromInts(sign, Size::Single) => glue(&ints(sign).map(nearest_single).collect::<Vec<i128>>(), 32),
        Change::FromInts(sign, Size::Double) => glue(&ints(sign).take(2).map(nearest_double).collect::<Vec<i128>>(), 64),
        Change::ToInts(sign, Size::Single) => glue(&[0, 1, 2, 3].map(|at| whole(f64::from(one[at]), sign, 32)), 32),
        Change::ToInts(sign, Size::Double) => low([0, 1].map(|at| whole(two[at], sign, 32))),
    }
}

/// 一語の整数を浮動小数点にして全ての欄に並べた値の定義。
pub(super) fn from_word(sign: Sign, size: Size, x: u64) -> u128 {
    let x = match sign {
        Sign::Signed => i128::from(x.cast_signed()),
        Sign::Unsigned => i128::from(x),
    };
    match size {
        Size::Single => glue(&[nearest_single(x); 4], 32),
        Size::Double => glue(&[nearest_double(x); 2], 64),
    }
}

/// 最下位の欄を一語の整数にした値の定義。
pub(super) fn to_word(sign: Sign, size: Size, a: u128) -> u64 {
    let x = match size {
        Size::Single => f64::from(singles(a)[0]),
        Size::Double => doubles(a)[0],
    };
    let bytes = whole(x, sign, 64).to_le_bytes();
    u64::from_le_bytes(core::array::from_fn(|at| bytes[at]))
}

/// 整数の列で書いた二項演算の定義。
pub(super) fn defined(op: VectorBin, a: u128, b: u128) -> u128 {
    let each = |bits: u32, sign: Sign, of: &dyn Fn(i128, i128) -> i128| {
        let lanes: Vec<i128> = seen(a, bits, sign).into_iter().zip(seen(b, bits, sign)).map(|(x, y)| of(x, y)).collect();
        glue(&lanes, bits)
    };
    let mask = |holds: bool| if holds { -1 } else { 0 };
    match op {
        VectorBin::And => each(1, Sign::Unsigned, &|x, y| x.strict_mul(y)),
        VectorBin::AndNot => each(1, Sign::Unsigned, &|x, y| i128::from(x == 1 && y == 0)),
        VectorBin::Or => each(1, Sign::Unsigned, &i128::max),
        VectorBin::Xor => each(1, Sign::Unsigned, &|x, y| i128::from(x != y)),
        VectorBin::Add(width) => each(width.bits(), Sign::Unsigned, &i128::strict_add),
        VectorBin::Sub(width) => each(width.bits(), Sign::Unsigned, &i128::strict_sub),
        VectorBin::MulWord => each(16, Sign::Signed, &i128::strict_mul),
        VectorBin::MulDword => each(32, Sign::Signed, &i128::strict_mul),
        VectorBin::MulQword => each(64, Sign::Signed, &i128::strict_mul),
        VectorBin::Equal(width) => each(width.bits(), Sign::Unsigned, &|x, y| mask(x == y)),
        VectorBin::Greater(width) => each(width.bits(), Sign::Signed, &|x, y| mask(x > y)),
        VectorBin::GreaterUnsigned(width) => each(width.lane().bits(), Sign::Unsigned, &|x, y| mask(x > y)),
        VectorBin::Min(sign, width) => each(width.lane().bits(), sign, &i128::min),
        VectorBin::Max(sign, width) => each(width.lane().bits(), sign, &i128::max),
        VectorBin::AddClamped(sign, width) => each(width.lane().bits(), sign, &|x, y| clamp(x.strict_add(y), width.lane().bits(), sign)),
        VectorBin::SubClamped(sign, width) => each(width.lane().bits(), sign, &|x, y| clamp(x.strict_sub(y), width.lane().bits(), sign)),
        VectorBin::Average(width) => each(width.lane().bits(), Sign::Unsigned, &|x, y| x.strict_add(y).strict_add(1).div_euclid(2)),
        VectorBin::MulLong(sign, half, width) => {
            let bits = width.lane().bits();
            let (a, b) = (seen(a, bits, sign), seen(b, bits, sign));
            let lanes: Vec<i128> = half_of(&a, half).iter().zip(half_of(&b, half)).map(|(x, y)| x.strict_mul(*y)).collect();
            glue(&lanes, bits.strict_mul(2))
        }
        VectorBin::Narrow(sign, from) => {
            let bits = from.lane().bits();
            let lanes: Vec<i128> = seen(a, bits, Sign::Signed).into_iter().chain(seen(b, bits, Sign::Signed)).map(|x| clamp(x, bits / 2, sign)).collect();
            glue(&lanes, bits / 2)
        }
        VectorBin::MulAdd => {
            let products: Vec<i128> = seen(a, 16, Sign::Signed).into_iter().zip(seen(b, 16, Sign::Signed)).map(|(x, y)| x.strict_mul(y)).collect();
            glue(&products.chunks(2).map(|pair| pair.iter().sum()).collect::<Vec<i128>>(), 32)
        }
        VectorBin::Float(op, Size::Single) => single_bin(op, a, b),
        VectorBin::Float(op, Size::Double) => double_bin(op, a, b),
        VectorBin::Swizzle => {
            let from = cut(a, 8);
            glue(&cut(b, 8).into_iter().map(|index| usize::try_from(index).ok().and_then(|index| from.get(index)).copied().unwrap_or(0)).collect::<Vec<i128>>(), 8)
        }
    }
}

/// 整数の列で書いた単項演算の定義。
pub(super) fn defined_one(op: VectorUn, a: u128) -> u128 {
    let each = |bits: u32, sign: Sign, of: &dyn Fn(i128) -> i128| glue(&seen(a, bits, sign).into_iter().map(of).collect::<Vec<i128>>(), bits);
    match op {
        VectorUn::Not => each(1, Sign::Unsigned, &|x| 1i128.strict_sub(x)),
        VectorUn::Abs(width) => each(width.bits(), Sign::Signed, &i128::abs),
        VectorUn::Neg(width) => each(width.bits(), Sign::Signed, &i128::strict_neg),
        VectorUn::CountOnes => each(8, Sign::Unsigned, &|x| (0..8).map(|bit| x >> bit & 1).sum()),
        VectorUn::Extend(sign, half, width) => {
            let bits = width.lane().bits();
            glue(half_of(&seen(a, bits, sign), half), bits.strict_mul(2))
        }
        VectorUn::Float(op, Size::Single) => single_un(op, a),
        VectorUn::Float(op, Size::Double) => double_un(op, a),
        VectorUn::Change(op) => changed(op, a),
        VectorUn::AddPairs(sign, width) => {
            let bits = width.lane().bits();
            glue(&seen(a, bits, sign).chunks(2).map(|pair| pair.iter().sum()).collect::<Vec<i128>>(), bits.strict_mul(2))
        }
    }
}
