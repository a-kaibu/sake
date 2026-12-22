//! SSE・SSE2 の欄ごとの計算 (状態に触れない関数)。欄の幅は [`Lane`] で表し、幅ごとの定数は表から引く
//! (幅の数から引き算で作らない。篩型の検査で桁あふれの無いことを確かめられる形)。

use crate::ieee::Size;
use crate::inst::sse::{Bits, Int, Lane, Lanes, Mix, Shift, Shuffle};

/// 幅 `width` の欄の全てのビット。
///
/// # 契約
/// - 後: 8・16・32・64 ビットの全て 1 @flux
#[flux_rs::spec(fn(Lane[@w]) -> u64[if w == Lane::B { 255 } else if w == Lane::W { 65535 } else if w == Lane::D { 4294967295 } else { 18446744073709551615 }])]
pub(crate) const fn mask(width: Lane) -> u64 {
    match width {
        Lane::B => 0xFF,
        Lane::W => 0xFFFF,
        Lane::D => 0xFFFF_FFFF,
        Lane::Q => u64::MAX,
    }
}

/// 128 ビットの中の幅 `width` の欄の数。
///
/// # 契約
/// - 後: 16・8・4・2 @flux
#[flux_rs::spec(fn(Lane[@w]) -> u32[if w == Lane::B { 16 } else if w == Lane::W { 8 } else if w == Lane::D { 4 } else { 2 }])]
pub(crate) const fn count(width: Lane) -> u32 {
    match width {
        Lane::B => 16,
        Lane::W => 8,
        Lane::D => 4,
        Lane::Q => 2,
    }
}

/// 計算するレジスタの幅 (MMX の 64 ビットか XMM の 128 ビット)。値は 128 ビットで持ち、MM の値は上の 64 ビットを 0 にする。
#[flux_rs::reflect]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Span {
    /// MM レジスタ (64 ビット)。
    Mm,
    /// XMM レジスタ (128 ビット)。
    Xmm,
}

/// 幅 `span` のレジスタの中の幅 `width` の欄の数。
///
/// # 契約
/// - 後: XMM なら [`count`]、MM ならその半分 (64 ビットの欄は 1) @test(unpacks_interleave_the_low_or_high_halves)
#[flux_rs::spec(fn(Lane[@w], Span) -> u32{v: v <= 16})]
const fn lanes_in(width: Lane, span: Span) -> u32 {
    match (span, width) {
        (Span::Xmm, _) => count(width),
        (Span::Mm, Lane::B) => 8,
        (Span::Mm, Lane::W) => 4,
        (Span::Mm, Lane::D) => 2,
        (Span::Mm, Lane::Q) => 1,
    }
}

/// 幅 `span` のレジスタの半分の中の幅 `width` の欄の数 ([`lanes_in`] の半分)。
///
/// # 契約
/// - 後: [`lanes_in`] の半分 (切り捨て) @test(unpacks_interleave_the_low_or_high_halves)
#[flux_rs::spec(fn(Lane, Span) -> u32{v: v <= 8})]
const fn half_count(width: Lane, span: Span) -> u32 {
    lanes_in(width, span) / 2
}

/// 幅 `width` の符号付きの値の範囲。
///
/// # 契約
/// - 後: (最小、最大)
///
/// 篩型で絞らない: 両端は幅の冪 (2^(bits-1) など) で、冪は篩型の整数には書けない
#[flux_rs::spec(fn(Lane) -> (i64, i64))]
const fn range(width: Lane) -> (i64, i64) {
    match width {
        Lane::B => (-0x80, 0x7F),
        Lane::W => (-0x8000, 0x7FFF),
        Lane::D => (-0x8000_0000, 0x7FFF_FFFF),
        Lane::Q => (i64::MIN, i64::MAX),
    }
}

/// 半分の幅 (PACKSSWB・PACKSSDW の詰めた先)。
///
/// # 契約
/// - 後: W は B、D は W、Q は D、B は B
const fn narrower(width: Lane) -> Lane {
    match width {
        Lane::B | Lane::W => Lane::B,
        Lane::D => Lane::W,
        Lane::Q => Lane::D,
    }
}

/// 幅 `width` の欄の値 `x` (下位のビット) を符号付きに広げる。
///
/// # 契約
/// - 後: `x` の下位 `width` ビットを 2 の補数として読んだ値
///
/// 篩型で絞らない: バイト列からの再構成はビット演算で、値の範囲は篩型に載らない
#[must_use]
#[flux_rs::spec(fn(Lane, u64) -> i64)]
pub fn signed(width: Lane, x: u64) -> i64 {
    let [b0, b1, b2, b3, ..] = x.to_le_bytes();
    match width {
        Lane::B => i64::from(i8::from_le_bytes([b0])),
        Lane::W => i64::from(i16::from_le_bytes([b0, b1])),
        Lane::D => i64::from(i32::from_le_bytes([b0, b1, b2, b3])),
        Lane::Q => i64::from_le_bytes(x.to_le_bytes()),
    }
}

/// 符号付きの値 `x` を幅 `width` の欄のビットにする (上は切り捨てる)。
///
/// # 契約
/// - 後: `x` の 2 の補数の下位 `width` ビット
///
/// 篩型で絞らない: ビットの切り詰めはビット演算で、値の範囲は篩型に載らない
#[flux_rs::spec(fn(Lane, i64) -> u64)]
const fn unsigned(width: Lane, x: i64) -> u64 {
    u64::from_le_bytes(x.to_le_bytes()) & mask(width)
}

/// 128 ビットの値の、幅 `width` の欄 `index`。
///
/// # 契約
/// - 後: 下位から `index` 番目の欄の値 (128 ビットの外なら 0) @test(sse_instructions_match_the_cpu)
///
/// 篩型で絞らない: 欄の取り出しはずらしとビットの切り詰め (結果は欄の幅に収まるが、ビット演算の値は篩型に載らない)。`index` は外なら 0 と決めているので全ての値を受け付ける
#[flux_rs::spec(fn(u128, Lane, u32) -> u64)]
#[must_use]
pub fn lane(value: u128, width: Lane, index: u32) -> u64 {
    let shifted = value.checked_shr(width.bits().saturating_mul(index)).unwrap_or(0);
    u64::try_from(shifted & u128::from(mask(width))).unwrap_or(0)
}

/// 128 ビットの値の、幅 `width` の欄 `index` を `lane` にした値。
///
/// # 契約
/// - 後: 欄 `index` だけを `lane` (欄の幅に切り詰める) にした値 (128 ビットの外なら `value` のまま) @test(sse_instructions_match_the_cpu)
///
/// 篩型で絞らない: 欄の書き換えはビット演算。`index` は外なら変えないと決めているので全ての値を受け付ける
#[flux_rs::spec(fn(u128, Lane, u32, u64) -> u128)]
#[must_use]
pub fn with_lane(value: u128, width: Lane, index: u32, lane: u64) -> u128 {
    let shift = width.bits().saturating_mul(index);
    let place = u128::from(mask(width)).checked_shl(shift).unwrap_or(0);
    let bits = u128::from(lane & mask(width)).checked_shl(shift).unwrap_or(0);
    (value & !place) | bits
}

/// 浮動小数点の欄の数と欄の幅 (欄の並び `lanes`)。
///
/// # 契約
/// - 後: (欄の数、欄の幅)
#[flux_rs::spec(fn(Lanes[@l]) -> (u32[if l == Lanes::Ps { 4 } else if l == Lanes::Pd { 2 } else { 1 }], Lane))]
pub(crate) const fn shape(lanes: Lanes) -> (u32, Lane) {
    (lanes.count(), width(lanes.size()).1)
}

/// 浮動小数点の値のバイト数と欄の幅。
///
/// # 契約
/// - 後: 単精度なら (4, 32 ビット)、倍精度なら (8, 64 ビット) @test(sse_instructions_match_the_cpu) @test(random_instructions_match_the_cpu)
#[flux_rs::spec(fn(Size[@s]) -> (u8[if s == Size::Single { 4 } else { 8 }], Lane))]
#[must_use]
pub const fn width(size: Size) -> (u8, Lane) {
    match size {
        Size::Single => (4, Lane::D),
        Size::Double => (8, Lane::Q),
    }
}

/// 幅 `width` の欄ごとに `each` を当てた 128 ビットの値。
///
/// # 契約
/// - 後: 欄 i が `each(a の欄 i, b の欄 i)` の値 @test(sse_instructions_match_the_cpu) @test(random_instructions_match_the_cpu)
///
/// 篩型で絞らない: 欄ごとのビット演算の組み立てで、入出力のビットは篩型に載らない
#[flux_rs::spec(fn(Lane, u128, u128, F) -> u128)]
#[must_use]
pub fn lanewise<F: Fn(u64, u64) -> u64>(width: Lane, a: u128, b: u128, each: F) -> u128 {
    let mut value = 0u128;
    for index in 0..count(width) {
        value = with_lane(value, width, index, each(lane(a, width, index), lane(b, width, index)));
    }
    value
}

/// 128 ビットのビットごとの演算。
///
/// # 契約
/// - 後: `a` と `b` の演算 `op` (AND・ANDN は `!a & b`・OR・XOR)
///
/// 篩型で絞らない: ビットごとの演算そのもので、値は篩型に載らない
#[flux_rs::spec(fn(Bits, u128, u128) -> u128)]
pub(crate) const fn bits(op: Bits, a: u128, b: u128) -> u128 {
    match op {
        Bits::And => a & b,
        Bits::AndNot => !a & b,
        Bits::Or => a | b,
        Bits::Xor => a ^ b,
    }
}

/// 各欄の最上位のビットを集めた値 (PMOVMSKB・MOVMSKPS・MOVMSKPD)。
///
/// # 契約
/// - 後: ビット i が欄 i の最上位のビットの値 @test(sse_instructions_match_the_cpu) @test(random_instructions_match_the_cpu)
///
/// 篩型で絞らない: ビットを集める演算で、値は篩型に載らない
#[flux_rs::spec(fn(Lane, u128) -> u32)]
#[must_use]
pub fn move_mask(width: Lane, value: u128) -> u32 {
    let top = mask(width) ^ (mask(width) >> 1);
    let mut gathered = 0u32;
    for index in 0..count(width) {
        if lane(value, width, index) & top != 0 {
            gathered |= 1u32.checked_shl(index).unwrap_or(0);
        }
    }
    gathered
}

/// 128 ビットを `count` バイトずらす (PSLLDQ・PSRLDQ、16 以上は 0)。
///
/// # 契約
/// - 後: `left` なら上へ、でなければ下へ `count` バイトずらした値 @test(sse_instructions_match_the_cpu) @test(random_instructions_match_the_cpu)
///
/// 篩型で絞らない: ずらしはビット演算で、値は篩型に載らない
#[flux_rs::spec(fn(bool, u128, u8) -> u128)]
#[must_use]
pub fn shift_bytes(left: bool, a: u128, count: u8) -> u128 {
    let by = u32::from(count).saturating_mul(8);
    if left { a.checked_shl(by).unwrap_or(0) } else { a.checked_shr(by).unwrap_or(0) }
}

/// CMPPS などの述語。
///
/// # 契約
/// - 後: 述語 `predicate` (下位 3 ビット) が順序 `order` で成り立つか、静かな NaN でも無効な演算になる述語か (LT・LE・NLT・NLE)
///
/// 篩型で絞らない: 述語の即値は下位 3 ビットだけを見るので全ての値を受け付け、戻り値は真偽
#[flux_rs::spec(fn(u8, Option<core::cmp::Ordering>) -> bool)]
pub(crate) fn predicate(predicate: u8, order: Option<core::cmp::Ordering>) -> bool {
    use core::cmp::Ordering::{Equal, Greater, Less};
    match predicate & 7 {
        0 => order == Some(Equal),
        1 => order == Some(Less),
        2 => matches!(order, Some(Less | Equal)),
        3 => order.is_none(),
        4 => order != Some(Equal),
        5 => order != Some(Less),
        6 => !matches!(order, Some(Less | Equal)),
        _ => matches!(order, Some(Less | Equal | Greater)),
    }
}

/// 述語が静かな NaN でも無効な演算になるか (LT・LE・NLT・NLE)。
///
/// # 契約
/// - 後: 述語の下位 3 ビットが 1・2・5・6 なら `true`
///
/// 篩型で絞らない: 述語の即値は下位 3 ビットだけを見るので全ての値を受け付け、戻り値は真偽
#[flux_rs::spec(fn(u8) -> bool)]
pub(crate) const fn signaling(predicate: u8) -> bool {
    matches!(predicate & 7, 1 | 2 | 5 | 6)
}

/// 欄ごとの整数の二項演算。
///
/// # 契約
/// - 後: 幅 `width` の欄 `a`・`b` の演算 `op` の値 (欄の幅に切り詰める)
///
/// 篩型で絞らない: 欄の値は生のビットの並びで、切り詰めはビット演算 (結果は欄の幅に収まるが値は篩型に載らない)
#[must_use]
#[flux_rs::spec(fn(Int, Lane, u64, u64) -> u64)]
pub fn int(op: Int, width: Lane, a: u64, b: u64) -> u64 {
    let m = mask(width);
    let (a, b) = (a & m, b & m);
    let (min, max) = range(width);
    let (x, y) = (signed(width, a), signed(width, b));
    let all = |condition: bool| if condition { m } else { 0 };
    let value = match op {
        Int::Add => a.wrapping_add(b),
        Int::Sub => a.wrapping_sub(b),
        Int::AddSigned => unsigned(width, x.saturating_add(y).clamp(min, max)),
        Int::SubSigned => unsigned(width, x.saturating_sub(y).clamp(min, max)),
        Int::AddUnsigned => a.saturating_add(b).min(m),
        Int::SubUnsigned => a.saturating_sub(b),
        Int::Equal => all(a == b),
        Int::Greater => all(x > y),
        Int::MulLow => unsigned(width, x.wrapping_mul(y)),
        Int::MulHigh => unsigned(width, x.wrapping_mul(y).wrapping_shr(width.bits())),
        Int::MulHighUnsigned => a.wrapping_mul(b).wrapping_shr(width.bits()),
        Int::Average => u64::try_from((u128::from(a).wrapping_add(u128::from(b)).wrapping_add(1)) >> 1).unwrap_or(0),
        Int::MinUnsigned => a.min(b),
        Int::MaxUnsigned => a.max(b),
        Int::MinSigned => unsigned(width, x.min(y)),
        Int::MaxSigned => unsigned(width, x.max(y)),
    };
    value & m
}

/// 欄ごとのシフト。
///
/// # 契約
/// - 後: 幅 `width` の欄 `a` を `count` だけずらした値 (欄の幅以上は、論理なら 0、算術なら符号で埋める)
///
/// 篩型で絞らない: ずらしはビット演算で、値は篩型に載らない
#[must_use]
#[flux_rs::spec(fn(Shift, Lane, u64, u64) -> u64)]
pub fn shift(op: Shift, width: Lane, a: u64, count: u64) -> u64 {
    let m = mask(width);
    let within = u32::try_from(count).ok().filter(|by| *by < width.bits());
    match (op, within) {
        (Shift::Left, Some(by)) => a.checked_shl(by).unwrap_or(0) & m,
        (Shift::Right, Some(by)) => (a & m).checked_shr(by).unwrap_or(0),
        (Shift::Left | Shift::Right, None) => 0,
        // 符号で広げた 64 ビットの値は、63 までずらせば欄の幅以上ずらしたのと同じ。
        (Shift::Arithmetic, _) => unsigned(width, signed(width, a).checked_shr(u32::try_from(count.min(63)).unwrap_or(63)).unwrap_or(0)),
    }
}

/// 16 ビットの欄 `at` どうしの符号付きの積 (PMADDWD)。
///
/// # 契約
/// - 後: `a` と `b` の欄 `at` を符号付きで掛けた値
///
/// 篩型で絞らない: 欄の取り出しと掛け算の値はビットの並びで、添字 `at` は外なら 0 の欄を読むので全ての値を受け付ける
#[flux_rs::spec(fn(u128, u128, u32) -> i64)]
fn word_product(a: u128, b: u128, at: u32) -> i64 {
    signed(Lane::W, lane(a, Lane::W, at)).wrapping_mul(signed(Lane::W, lane(b, Lane::W, at)))
}

/// 二つの値の下半分か上半分の欄を交互に並べる (PUNPCKL*/PUNPCKH*)。
///
/// # 契約
/// - 後: 欄幅 `width` で、幅 `span` のレジスタの `a` と `b` の `base` からの半分を交互に並べた値
///
/// 篩型で絞らない: 欄の並べ替えはビット演算で、値は篩型に載らない
#[flux_rs::spec(fn(Lane, Span, u32, u128, u128) -> u128)]
fn unpack(width: Lane, span: Span, base: u32, a: u128, b: u128) -> u128 {
    let mut value = 0u128;
    for index in 0..half_count(width, span) {
        value = with_lane(value, width, index.wrapping_mul(2), lane(a, width, base.wrapping_add(index)));
        value = with_lane(value, width, index.wrapping_mul(2).wrapping_add(1), lane(b, width, base.wrapping_add(index)));
    }
    value
}

/// 二つの値の欄を符号付きで飽和させ、狭い欄に詰める (PACKSS*/PACKUSWB)。
///
/// # 契約
/// - 後: 幅 `span` のレジスタの `a` の欄、続けて `b` の欄を `min..=max` に飽和させ、欄幅 `narrow` で下から並べた値
///
/// 篩型で絞らない: 欄の詰め込みはビット演算で、値は篩型に載らない
#[flux_rs::spec(fn(Lane, Span, Lane, u128, u128, i64, i64) -> u128)]
fn pack(width: Lane, span: Span, narrow: Lane, a: u128, b: u128, min: i64, max: i64) -> u128 {
    let count = lanes_in(width, span);
    let mut packed = 0u128;
    for index in 0..count {
        let low = signed(width, lane(a, width, index)).clamp(min, max);
        let high = signed(width, lane(b, width, index)).clamp(min, max);
        packed = with_lane(packed, narrow, index, unsigned(narrow, low));
        packed = with_lane(packed, narrow, count.wrapping_add(index), unsigned(narrow, high));
    }
    packed
}

/// 8 バイトの差の絶対値の和 (PSADBW の半分)。
///
/// # 契約
/// - 後: `a` と `b` のバイト欄 `first..first+8` の差の絶対値の和
///
/// 篩型で絞らない: 欄の取り出しはビット演算で、和の値は篩型に載らない
#[flux_rs::spec(fn(u128, u128, u32) -> u64)]
fn byte_distance(a: u128, b: u128, first: u32) -> u64 {
    let mut sum = 0u64;
    for index in first..first.wrapping_add(8) {
        sum = sum.wrapping_add(lane(a, Lane::B, index).abs_diff(lane(b, Lane::B, index)));
    }
    sum
}

/// 欄を並べ替える・混ぜる・詰める演算。
///
/// # 契約
/// - 後: 演算 `op` の、幅 `span` のレジスタの一つ目 `a` と二つ目 `b` からの結果 (MM なら上の 64 ビットは 0) @test(sse_instructions_match_the_cpu) @test(mmx_instructions_match_the_cpu)
///
/// 篩型で絞らない: 欄の並べ替え・詰め込みはビット演算で、値は篩型に載らない
#[flux_rs::spec(fn(Mix, Span, u128, u128) -> u128)]
pub(crate) fn mix(op: Mix, span: Span, a: u128, b: u128) -> u128 {
    let value = match op {
        Mix::UnpackLow(width) => unpack(width, span, 0, a, b),
        Mix::UnpackHigh(width) => unpack(width, span, half_count(width, span), a, b),
        Mix::PackSigned(width) => {
            let narrow = narrower(width);
            let (min, max) = range(narrow);
            pack(width, span, narrow, a, b, min, max)
        }
        Mix::PackUnsigned => pack(Lane::W, span, Lane::B, a, b, 0, 0xFF),
        Mix::MulWide => {
            let mut value = 0u128;
            for index in 0..lanes_in(Lane::Q, span) {
                value = with_lane(value, Lane::Q, index, lane(a, Lane::D, index.wrapping_mul(2)).wrapping_mul(lane(b, Lane::D, index.wrapping_mul(2))));
            }
            value
        }
        Mix::MulAdd => {
            let mut value = 0u128;
            for index in 0..lanes_in(Lane::D, span) {
                let sum = word_product(a, b, index.wrapping_mul(2)).wrapping_add(word_product(a, b, index.wrapping_mul(2).wrapping_add(1)));
                value = with_lane(value, Lane::D, index, unsigned(Lane::D, sum));
            }
            value
        }
        Mix::SumAbsDiff => {
            let mut value = 0u128;
            for index in 0..lanes_in(Lane::Q, span) {
                value = with_lane(value, Lane::Q, index, byte_distance(a, b, index.wrapping_mul(8)));
            }
            value
        }
    };
    narrow_to(span, value)
}

/// 幅 `span` のレジスタに収まる部分 (MM なら下の 64 ビット)。
///
/// # 契約
/// - 後: XMM なら `value`、MM なら上の 64 ビットを 0 にした値 @test(mmx_instructions_match_the_cpu)
///
/// 篩型で絞らない: 値は生のビットの並び
#[flux_rs::spec(fn(Span, u128) -> u128)]
pub(crate) const fn narrow_to(span: Span, value: u128) -> u128 {
    match span {
        Span::Xmm => value,
        Span::Mm => value & 0xFFFF_FFFF_FFFF_FFFF,
    }
}

/// 即値で欄を選ぶ並べ替え。
///
/// # 契約
/// - 後: 形 `kind` と即値 `order` で、一つ目 `a` と二つ目 `b` から選んだ 128 ビットの結果
///
/// 篩型で絞らない: 欄の選択は即値のビットを読むビット演算で、値は篩型に載らない
#[flux_rs::spec(fn(Shuffle, u8, u128, u128) -> u128)]
pub(crate) fn shuffle(kind: Shuffle, order: u8, a: u128, b: u128) -> u128 {
    let pick = |at: u32| u32::from(order >> (at * 2) & 3);
    match kind {
        Shuffle::Singles => {
            let mut value = 0u128;
            for index in 0..4 {
                let source = if index < 2 { a } else { b };
                value = with_lane(value, Lane::D, index, lane(source, Lane::D, pick(index)));
            }
            value
        }
        Shuffle::Doubles => {
            let low = lane(a, Lane::Q, u32::from(order & 1));
            let high = lane(b, Lane::Q, u32::from(order >> 1 & 1));
            with_lane(u128::from(low), Lane::Q, 1, high)
        }
        Shuffle::Dwords => {
            let mut value = 0u128;
            for index in 0..4 {
                value = with_lane(value, Lane::D, index, lane(b, Lane::D, pick(index)));
            }
            value
        }
        Shuffle::LowWords | Shuffle::HighWords => {
            let base: u32 = if kind == Shuffle::HighWords { 4 } else { 0 };
            let mut value = b;
            for index in 0..4 {
                value = with_lane(value, Lane::W, base.wrapping_add(index), lane(b, Lane::W, base.wrapping_add(pick(index))));
            }
            value
        }
    }
}

#[cfg(test)]
mod tests;
