//! 128 ビットの値の演算の、SMT-LIB2 の式 (QF_BV)。欄ごとに切り出して計算し、上の欄から順につなぐ。

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use sake_cpu::ieee::Size;
use sake_cpu::inst::sse::{Lane, Shift};

use crate::ir::vector::{Change, FloatBin, Half, Packed, Sign, VectorBin, VectorUn, lane_of};
use crate::ir::Value;

use super::float;

/// 値 `x` の、幅 `bits` の欄 `index`。
///
/// # 契約
/// - 後: 欄を切り出す式
///
/// 篩型で絞らない: 欄の番号はどの値でも (式を書くだけ)
#[flux_rs::spec(fn(&str, u32, u32) -> String)]
fn part(x: &str, bits: u32, index: u32) -> String {
    let low = bits.saturating_mul(index);
    format!("((_ extract {} {low}) {x})", low.saturating_add(bits).saturating_sub(1))
}

/// 幅 `bits` の欄ごとの式 `each(欄の番号)` を、上の欄から順につないだ 128 ビットの式。
///
/// # 契約
/// - 前: `bits` は 128 の約数で 64 以下 @caller
/// - 後: 欄をつないだ式
///
/// 篩型で絞らない: 幅はどの値でも (0 なら欄が無い)
#[flux_rs::spec(fn<F>(u32, F) -> String)]
fn joined<F: Fn(u32) -> String>(bits: u32, each: F) -> String {
    let count = u128::BITS.checked_div(bits).unwrap_or(0);
    let lanes: Vec<String> = (0..count).rev().map(each).collect();
    format!("(concat {})", lanes.join(" "))
}

/// 幅 `bits` の定数 `value` (幅に切る)。
///
/// # 契約
/// - 後: `value` の下位 `bits` ビットの定数
///
/// 篩型で絞らない: ビットの並びはどの値でも
#[flux_rs::spec(fn(u32, u64) -> String)]
fn number(bits: u32, value: u64) -> String {
    let cut = if bits >= u64::BITS { value } else { value & 1u64.wrapping_shl(bits).wrapping_sub(1) };
    format!("(_ bv{cut} {bits})")
}

/// `bits` だけ広げる関数の名前。
///
/// # 契約
/// - 後: 符号つきなら符号を、符号なしなら 0 を広げる関数
///
/// 篩型で絞らない: 幅はどの値でも (式を書くだけ)
#[flux_rs::spec(fn(Sign, u32) -> String)]
fn extend(sign: Sign, bits: u32) -> String {
    match sign {
        Sign::Signed => format!("(_ sign_extend {bits})"),
        Sign::Unsigned => format!("(_ zero_extend {bits})"),
    }
}

/// 符号つきの式 `x` (幅 `wide`) を、幅 `bits` の整数 (`sign`) の範囲に切り詰めた、幅 `bits` の式。
///
/// # 契約
/// - 前: `bits` は `wide` より小さい @caller
/// - 後: 範囲の外なら近い方の端の値
///
/// 篩型で絞らない: 幅はどの値でも (式を書くだけ)
#[flux_rs::spec(fn(Sign, &str, u32, u32) -> String)]
fn clamped(sign: Sign, x: &str, wide: u32, bits: u32) -> String {
    let top = 1u64.wrapping_shl(bits.saturating_sub(1));
    let (min, max) = match sign {
        Sign::Signed => (0u64.wrapping_sub(top), top.wrapping_sub(1)),
        Sign::Unsigned => (0, top.wrapping_shl(1).wrapping_sub(1)),
    };
    let (low, high) = (number(wide, min), number(wide, max));
    let cut = part(x, bits, 0);
    format!("(ite (bvslt {x} {low}) {} (ite (bvsgt {x} {high}) {} {cut}))", number(bits, min), number(bits, max))
}

/// 欄ごとの演算 `name(a の欄, b の欄)`。
///
/// # 契約
/// - 後: 欄ごとに当てた 128 ビットの式
fn each(width: Lane, a: &str, b: &str, name: &str) -> String {
    let bits = width.bits();
    joined(bits, |at| format!("({name} {} {})", part(a, bits, at), part(b, bits, at)))
}

/// 欄ごとの比較 `name(a の欄, b の欄)` の覆い。
///
/// # 契約
/// - 後: 成り立つ欄は全てのビットが 1、他は 0 の 128 ビットの式
fn compared(width: Lane, a: &str, b: &str, name: &str) -> String {
    let bits = width.bits();
    joined(bits, |at| format!("(ite ({name} {} {}) {} {})", part(a, bits, at), part(b, bits, at), number(bits, u64::MAX), number(bits, 0)))
}

/// 欄ごとの大小で選ぶ演算。
///
/// # 契約
/// - 後: `name(a の欄, b の欄)` が成り立てば `a` の欄、他は `b` の欄
fn chosen(width: Lane, a: &str, b: &str, name: &str) -> String {
    let bits = width.bits();
    joined(bits, |at| {
        let (x, y) = (part(a, bits, at), part(b, bits, at));
        format!("(ite ({name} {x} {y}) {x} {y})")
    })
}

/// 切り詰める和か差 `name`。
///
/// # 契約
/// - 後: 欄ごとに 2 ビット広げて計算し、欄の範囲に切り詰めた 128 ビットの式
fn saturated(sign: Sign, width: Lane, a: &str, b: &str, name: &str) -> String {
    let bits = width.bits();
    let up = extend(sign, 2);
    joined(bits, |at| clamped(sign, &format!("({name} ({up} {}) ({up} {}))", part(a, bits, at), part(b, bits, at)), bits.saturating_add(2), bits))
}

/// 二項演算の式。
///
/// # 契約
/// - 後: [`VectorBin::apply`] と同じ値の式 @test(vector_formulas_mean_what_the_lane_functions_compute)
fn bin(op: VectorBin, a: &str, b: &str) -> String {
    let sided = |sign: Sign, signed: &'static str, unsigned: &'static str| match sign {
        Sign::Signed => signed,
        Sign::Unsigned => unsigned,
    };
    match op {
        VectorBin::And => format!("(bvand {a} {b})"),
        VectorBin::AndNot => format!("(bvand {a} (bvnot {b}))"),
        VectorBin::Or => format!("(bvor {a} {b})"),
        VectorBin::Xor => format!("(bvxor {a} {b})"),
        VectorBin::Add(width) => each(width, a, b, "bvadd"),
        VectorBin::Sub(width) => each(width, a, b, "bvsub"),
        VectorBin::MulWord => each(Lane::W, a, b, "bvmul"),
        VectorBin::MulDword => each(Lane::D, a, b, "bvmul"),
        VectorBin::MulQword => each(Lane::Q, a, b, "bvmul"),
        VectorBin::Equal(width) => compared(width, a, b, "="),
        VectorBin::Greater(width) => compared(width, a, b, "bvsgt"),
        VectorBin::GreaterUnsigned(width) => compared(width.lane(), a, b, "bvugt"),
        VectorBin::Min(sign, width) => chosen(width.lane(), a, b, sided(sign, "bvslt", "bvult")),
        VectorBin::Max(sign, width) => chosen(width.lane(), a, b, sided(sign, "bvsgt", "bvugt")),
        VectorBin::AddClamped(sign, width) => saturated(sign, width.lane(), a, b, "bvadd"),
        VectorBin::SubClamped(sign, width) => saturated(sign, width.lane(), a, b, "bvsub"),
        VectorBin::Average(width) => {
            let bits = width.lane().bits();
            let one = number(bits.saturating_add(1), 1);
            joined(bits, |at| format!("((_ extract {bits} 1) (bvadd (bvadd ((_ zero_extend 1) {}) ((_ zero_extend 1) {})) {one}))", part(a, bits, at), part(b, bits, at)))
        }
        VectorBin::MulLong(sign, half, width) => {
            let bits = width.lane().bits();
            let up = extend(sign, bits);
            joined(width.doubled().bits(), |at| {
                let at = halved(half, width.doubled(), at);
                format!("(bvmul ({up} {}) ({up} {}))", part(a, bits, at), part(b, bits, at))
            })
        }
        VectorBin::Narrow(sign, from) => {
            let (wide, bits) = (from.lane().bits(), from.halved().bits());
            let count = u128::BITS.checked_div(wide).unwrap_or(0);
            joined(bits, |at| {
                let x = match at.checked_sub(count) {
                    None => part(a, wide, at),
                    Some(at) => part(b, wide, at),
                };
                clamped(sign, &x, wide, bits)
            })
        }
        VectorBin::MulAdd => joined(32, |at| {
            let product = |at: u32| format!("(bvmul ((_ sign_extend 16) {}) ((_ sign_extend 16) {}))", part(a, 16, at), part(b, 16, at));
            let first = at.saturating_mul(2);
            format!("(bvadd {} {})", product(first), product(first.saturating_add(1)))
        }),
        VectorBin::Float(FloatBin::Compare(order), size) => {
            let (name, bits) = (float::order(order, size), float::bits(size));
            joined(bits, |at| spread(bits, &format!("({name} {} {})", part(a, bits, at), part(b, bits, at))))
        }
        VectorBin::Float(op, size) => each(lane_of(size), a, b, &float::bin(op, size)),
        VectorBin::Swizzle => joined(8, |at| {
            let index = part(b, 8, at);
            (0..16).fold(number(8, 0), |rest, from| format!("(ite (= {index} {}) {} {rest})", number(8, u64::from(from)), part(a, 8, from)))
        }),
    }
}

/// 真偽の 1 ビットの式 `holds` を、幅 `bits` の全てのビットへ広げた式。
///
/// # 契約
/// - 後: 1 なら全てのビットが 1、0 なら 0 の式
///
/// 篩型で絞らない: 幅はどの値でも (式を書くだけ)
#[flux_rs::spec(fn(u32, &str) -> String)]
fn spread(bits: u32, holds: &str) -> String {
    format!("((_ sign_extend {}) {holds})", bits.saturating_sub(1))
}

/// 欄の種類の変換の式。
///
/// # 契約
/// - 後: 変換した欄をつないだ 128 ビットの式 @test(vector_formulas_mean_what_the_lane_functions_compute)
fn change(op: Change, a: &str) -> String {
    let name = float::change(op);
    let one = |bits: u32, at: u32| format!("({name} {})", part(a, bits, at));
    // 下の二つだけを作り、上は 0。
    let low = |at: u32| if at < 2 { one(64, at) } else { number(32, 0) };
    match op {
        Change::Promote | Change::FromInts(_, Size::Double) => joined(64, |at| one(32, at)),
        Change::Demote | Change::ToInts(_, Size::Double) => joined(32, low),
        Change::FromInts(_, Size::Single) | Change::ToInts(_, Size::Single) => joined(32, |at| one(32, at)),
    }
}

/// 半分 `half` の、倍の幅 `doubled` の欄 `at` に当たる欄の番号。
///
/// # 契約
/// - 後: 下位なら `at`、上位なら `at` に倍の幅の欄の数を足した番号
///
/// 篩型で絞らない: 番号はどの値でも
#[flux_rs::spec(fn(Half, Lane, u32) -> u32)]
fn halved(half: Half, doubled: Lane, at: u32) -> u32 {
    match half {
        Half::Low => at,
        Half::High => at.saturating_add(u128::BITS.checked_div(doubled.bits()).unwrap_or(0)),
    }
}

/// 単項演算の式。
///
/// # 契約
/// - 後: [`VectorUn::apply`] と同じ値の式 @test(vector_formulas_mean_what_the_lane_functions_compute)
fn un(op: VectorUn, a: &str) -> String {
    match op {
        VectorUn::Not => format!("(bvnot {a})"),
        VectorUn::Abs(width) => {
            let bits = width.bits();
            joined(bits, |at| {
                let x = part(a, bits, at);
                format!("(ite (bvslt {x} {}) (bvneg {x}) {x})", number(bits, 0))
            })
        }
        VectorUn::Neg(width) => joined(width.bits(), |at| format!("(bvneg {})", part(a, width.bits(), at))),
        VectorUn::CountOnes => joined(8, |at| {
            let x = part(a, 8, at);
            let bits: Vec<String> = (0..8).map(|bit| format!("((_ zero_extend 7) {})", part(&x, 1, bit))).collect();
            format!("(bvadd {})", bits.join(" "))
        }),
        VectorUn::Extend(sign, half, width) => {
            let bits = width.lane().bits();
            let up = extend(sign, bits);
            joined(width.doubled().bits(), |at| format!("({up} {})", part(a, bits, halved(half, width.doubled(), at))))
        }
        VectorUn::Float(op, size) => {
            let (name, bits) = (float::un(op, size), float::bits(size));
            joined(bits, |at| format!("({name} {})", part(a, bits, at)))
        }
        VectorUn::Change(op) => change(op, a),
        VectorUn::AddPairs(sign, width) => {
            let bits = width.lane().bits();
            let up = extend(sign, bits);
            joined(width.doubled().bits(), |at| {
                let first = at.saturating_mul(2);
                format!("(bvadd ({up} {}) ({up} {}))", part(a, bits, first), part(a, bits, first.saturating_add(1)))
            })
        }
    }
}

/// 演算 `op` の式。使う値の名前は `name` が返す。
///
/// # 契約
/// - 後: [`crate::ir::vector::Lanes::apply`] と同じ値の式 @test(vector_formulas_mean_what_the_lane_functions_compute)
pub(crate) fn formula(op: Packed, name: impl Fn(Value) -> String) -> String {
    match op {
        Packed::Const([low, high]) => format!("(concat #x{high:016x} #x{low:016x})"),
        Packed::Join([low, high]) => format!("(concat {} {})", name(high), name(low)),
        Packed::Splat(width, value) => {
            let one = part(&name(value), width.bits(), 0);
            joined(width.bits(), |_| one.clone())
        }
        Packed::Bin(op, [a, b]) => bin(op, &name(a.0), &name(b.0)),
        Packed::Un(op, a) => un(op, &name(a.0)),
        Packed::Shift(op, width, a, by) => {
            let bits = width.bits();
            let by = part(&format!("(bvand {} {})", name(by), number(u64::BITS, u64::from(bits.saturating_sub(1)))), bits, 0);
            let op = match op {
                Shift::Left => "bvshl",
                Shift::Right => "bvlshr",
                Shift::Arithmetic => "bvashr",
            };
            let a = name(a.0);
            joined(bits, |at| format!("({op} {} {by})", part(&a, bits, at)))
        }
        Packed::Pick(mask, [a, b]) => {
            let mask = name(mask.0);
            format!("(bvor (bvand {} {mask}) (bvand {} (bvnot {mask})))", name(a.0), name(b.0))
        }
        Packed::Shuffle([a, b], order) => {
            let (a, b) = (name(a.0), name(b.0));
            let bytes: Vec<String> = order.iter().rev().map(|at| part(if at & 16 == 0 { &a } else { &b }, 8, u32::from(at & 15))).collect();
            format!("(concat {})", bytes.join(" "))
        }
        Packed::Half(a, half) => part(&name(a.0), 64, u32::from(half == Half::High)),
        Packed::FromWord(sign, size, value) => {
            let (name, value) = (float::whole(false, sign, u64::BITS, size), name(value));
            joined(float::bits(size), |_| format!("({name} {value})"))
        }
        Packed::ToWord(sign, size, a) => format!("({} {})", float::whole(true, sign, u64::BITS, size), part(&name(a.0), float::bits(size), 0)),
        Packed::Test(order, size, [a, b]) => {
            let bits = float::bits(size);
            format!("((_ zero_extend {}) ({} {} {}))", u64::BITS.saturating_sub(1), float::order(order, size), part(&name(a.0), bits, 0), part(&name(b.0), bits, 0))
        }
        Packed::Mask(width, a) => {
            let a = name(a.0);
            let count = u128::BITS.checked_div(width.bits()).unwrap_or(0);
            let tops: Vec<String> = (0..count).rev().map(|at| part(&part(&a, width.bits(), at), 1, width.bits().saturating_sub(1))).collect();
            format!("((_ zero_extend {}) (concat {}))", u64::BITS.saturating_sub(count), tops.join(" "))
        }
    }
}
