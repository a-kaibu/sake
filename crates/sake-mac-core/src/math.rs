//! libm の関数のうち、答えが IEEE 754 で一通りに決まるもの。NaN と定義域の外の形は macOS 26 の libSystem の答え
//! (kikizake の組 dynamic)。

use core::cmp::Ordering;

use sake_num::Clamped as _;

const QUIET: u64 = 1 << 51;
/// 正の静かな NaN (`fmod` の定義域の外)。
const INVALID: u64 = 0x7FF8_0000_0000_0000;
/// x86 の計算が作る NaN (`fma` と `remainder` の定義域の外)。
const DEFAULT: u64 = 0xFFF8_0000_0000_0000;

/// x87 の拡張倍精度の数 (`long double`)。
#[derive(Clone, Copy, Debug)]
pub struct Extended {
    /// 先頭の 1 を含む仮数。
    pub significand: u64,
    /// 符号と指数。
    pub top: u16,
}

/// 関数と引数。
#[derive(Clone, Copy, Debug)]
pub enum Call {
    /// `fma(x, y, z)`
    Fma {
        /// 掛ける数。
        x: f64,
        /// 掛ける数。
        y: f64,
        /// 足す数。
        z: f64,
    },
    /// `fmod(x, y)`
    Fmod {
        /// 割られる数。
        x: f64,
        /// 割る数。
        y: f64,
    },
    /// `remainder(x, y)`
    Remainder {
        /// 割られる数。
        x: f64,
        /// 割る数。
        y: f64,
    },
    /// `frexp(x, exponent)`
    Frexp {
        /// 分ける数。
        x: f64,
    },
    /// `ldexp(x, n)` と `scalbln(x, n)`
    Ldexp {
        /// 掛けられる数。
        x: f64,
        /// 2 の指数。
        n: i64,
    },
    /// `scalb(x, n)`
    Scalb {
        /// 掛けられる数。
        x: f64,
        /// 2 の指数 (端数は捨てる)。
        n: f64,
    },
    /// `modf(x, whole)`
    Modf {
        /// 分ける数。
        x: f64,
    },
    /// `nextafter(x, y)`
    Nextafter {
        /// 始めの数。
        x: f64,
        /// 向かう先。
        y: f64,
    },
    /// `nexttoward(x, toward)`
    Nexttoward {
        /// 始めの数。
        x: f64,
        /// 向かう先。
        toward: Extended,
    },
    /// `fdim(x, y)`
    Fdim {
        /// 引かれる数。
        x: f64,
        /// 引く数。
        y: f64,
    },
    /// `floor(x)`
    Floor {
        /// 下へ丸める数。
        x: f64,
    },
    /// `trunc(x)`
    Trunc {
        /// 0 の方へ丸める数。
        x: f64,
    },
    /// `logb(x)`
    Logb {
        /// 指数を取る数。
        x: f64,
    },
}

/// 戻り値と、ポインタの先に書くもの。
#[derive(Clone, Copy, Debug)]
pub enum Answer {
    /// 戻り値だけ。
    Value(f64),
    /// `frexp` の仮数と指数。
    Exponent {
        /// 戻り値。
        value: f64,
        /// `int *` に書く指数。
        exponent: i32,
    },
    /// `modf` の端数と整数の部分。
    Parts {
        /// 戻り値。
        fraction: f64,
        /// `double *` に書く整数の部分。
        whole: f64,
    },
}

const fn quieted(x: f64) -> f64 {
    f64::from_bits(x.to_bits() | QUIET)
}

/// `arguments` に NaN があれば最初のものを静かな NaN にした値、無ければ `value`。
fn or_nan(arguments: &[f64], value: f64) -> f64 {
    for argument in arguments {
        if argument.is_nan() {
            return quieted(*argument);
        }
    }
    value
}

/// 有限の数の端数を捨てた整数。`i32` の端で止まる。
fn truncated(n: f64) -> i32 {
    let (mantissa, power) = libm::frexp(n);
    // (絶対値は 2^(power-1) 以上 2^power 未満)
    let magnitude = match u32::try_from(power) {
        Ok(power @ 1..=31) => i32::clamped(((mantissa.abs().to_bits() & 0x000F_FFFF_FFFF_FFFF) | 1 << 52) >> (53_u32.saturating_sub(power) % 64)),
        Ok(0) | Err(_) => 0,
        Ok(_) => i32::MAX,
    };
    if n < 0.0 { magnitude.saturating_neg() } else { magnitude }
}

/// 2 の指数。`x` は 0 でない有限の数。
fn exponent(x: f64) -> i32 {
    libm::frexp(x).1.saturating_sub(1)
}

fn frexp(x: f64) -> (f64, i32) {
    // (NaN は、知らせる NaN もそのまま返す)
    if x.is_finite() && x != 0.0 { libm::frexp(x) } else { (x, 0) }
}

fn scalb(x: f64, n: f64) -> f64 {
    if x.is_nan() || n.is_nan() {
        or_nan(&[x], quieted(n))
    } else if x == 0.0 || x.is_infinite() {
        x
    } else if n == f64::INFINITY {
        x * n
    } else if n == f64::NEG_INFINITY {
        x / -n
    } else {
        libm::ldexp(x, truncated(n))
    }
}

/// 大きさの順。指数と、先頭の 1 を 63 ビット目に置いた仮数。
const fn order(significand: u64, exponent: i32) -> (i32, u64) {
    let zeros = significand.leading_zeros();
    if significand == 0 { (i32::MIN, 0) } else { (exponent.saturating_sub_unsigned(zeros), significand << (zeros % 64)) }
}

fn nexttoward(x: f64, toward: Extended) -> f64 {
    let negative = toward.top & 0x8000 != 0;
    let field = toward.top & 0x7FFF;
    if x.is_nan() {
        return quieted(x);
    }
    if field == 0x7FFF && toward.significand << 1 != 0 {
        return f64::from_bits(u64::from(negative) << 63 | INVALID | (toward.significand << 1) >> 12);
    }
    let target = if field == 0x7FFF { (i32::MAX, 0) } else { order(toward.significand, i32::from(field.max(1)).saturating_sub(16383)) };
    // (`x` の仮数は 53 ビットで、`frexp` の [0.5, 1) を 2^64 倍にすれば先頭が 63 ビット目に来る)
    let own = if x == 0.0 {
        (i32::MIN, 0)
    } else if x.is_infinite() {
        (i32::MAX, 0)
    } else {
        let mantissa = libm::frexp(x.abs()).0.to_bits();
        (exponent(x), (mantissa & 0x000F_FFFF_FFFF_FFFF | 1 << 52) << 11)
    };
    let same_sign = x.is_sign_negative() == negative;
    let equal = own == target && (same_sign || x == 0.0);
    if equal {
        return x.abs().copysign(if negative { -1.0 } else { 1.0 });
    }
    let above = if same_sign { (target > own) != negative } else { !negative };
    libm::nextafter(x, if above { f64::INFINITY } else { f64::NEG_INFINITY })
}

/// 関数の答え。どれも errno は変えない。
///
/// # 契約
/// - 後: 有限の数の `frexp` と `ldexp` は行って戻る @test(a_number_is_taken_apart_and_put_together)
/// - 後: `fmod` と `remainder` の余りは割る数より小さい @test(a_rest_is_smaller_than_the_divisor)
/// - 後: `nexttoward` は、倍精度の数へ向かうなら `nextafter` と同じ @test(toward_a_double_is_nextafter)
#[must_use]
pub fn evaluate(call: Call) -> Answer {
    let value = match call {
        // (x86 の積和が NaN を選ぶ順は、二つめ、一つめ、三つめ)
        Call::Fma { x, y, z } => {
            let value = libm::fma(x, y, z);
            or_nan(&[y, x, z], if value.is_nan() { f64::from_bits(DEFAULT) } else { value })
        }
        Call::Fmod { x, y } => or_nan(&[x, y], if x.is_infinite() || y == 0.0 { f64::from_bits(INVALID) } else { libm::fmod(x, y) }),
        Call::Remainder { x, y } => or_nan(&[x, y], if x.is_infinite() || y == 0.0 { f64::from_bits(DEFAULT) } else { libm::remainder(x, y) }),
        Call::Frexp { x } => {
            let (value, exponent) = frexp(x);
            return Answer::Exponent { value, exponent };
        }
        Call::Modf { x } => {
            let (fraction, whole) = if x.is_nan() { (x, x) } else { libm::modf(x) };
            return Answer::Parts { fraction, whole };
        }
        // (指数は `int` の端で止めても答えが変わらない)
        Call::Ldexp { x, n } => or_nan(&[x], libm::ldexp(x, i32::clamped(n))),
        Call::Scalb { x, n } => scalb(x, n),
        Call::Nextafter { x, y } => or_nan(&[x, y], libm::nextafter(x, y)),
        Call::Nexttoward { x, toward } => nexttoward(x, toward),
        Call::Fdim { x, y } => or_nan(&[x, y], if x.partial_cmp(&y) == Some(Ordering::Greater) { x - y } else { 0.0 }),
        Call::Floor { x } => or_nan(&[x], libm::floor(x)),
        Call::Trunc { x } => or_nan(&[x], libm::trunc(x)),
        Call::Logb { x } => {
            if x.is_nan() {
                x
            } else if x.is_infinite() {
                f64::INFINITY
            } else if x == 0.0 {
                f64::NEG_INFINITY
            } else {
                f64::from(exponent(x))
            }
        }
    };
    Answer::Value(value)
}

#[cfg(test)]
mod tests;
