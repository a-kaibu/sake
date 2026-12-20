//! SSE・SSE2 の欄ごとの計算 (状態に触れない関数)。欄の幅は [`Lane`] で表し、幅ごとの定数は表から引く
//! (幅の数から引き算で作らない。篩型の検査で桁あふれの無いことを確かめられる形)。

use crate::ieee::Size;
use crate::inst::sse::{Bits, Int, Lane, Lanes, Mix, Shift, Shuffle};

/// 幅 `width` の欄の全てのビット。
///
/// # 契約
/// - 後: 8・16・32・64 ビットの全て 1 @flux
#[flux_rs::spec(fn(Lane[@w]) -> u64[if w == Lane::B { 255 } else if w == Lane::W { 65535 } else if w == Lane::D { 4294967295 } else { 18446744073709551615 }])]
pub(super) const fn mask(width: Lane) -> u64 {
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
pub(super) const fn count(width: Lane) -> u32 {
    match width {
        Lane::B => 16,
        Lane::W => 8,
        Lane::D => 4,
        Lane::Q => 2,
    }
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
#[flux_rs::spec(fn(Lane, u64) -> i64)]
pub(super) fn signed(width: Lane, x: u64) -> i64 {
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
pub(super) fn lane(value: u128, width: Lane, index: u32) -> u64 {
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
pub(super) fn with_lane(value: u128, width: Lane, index: u32, lane: u64) -> u128 {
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
pub(super) const fn shape(lanes: Lanes) -> (u32, Lane) {
    (lanes.count(), width(lanes.size()).1)
}

/// 浮動小数点の値のバイト数と欄の幅。
///
/// # 契約
/// - 後: 単精度なら (4, 32 ビット)、倍精度なら (8, 64 ビット)
#[flux_rs::spec(fn(Size[@s]) -> (u8[if s == Size::Single { 4 } else { 8 }], Lane))]
pub(super) const fn width(size: Size) -> (u8, Lane) {
    match size {
        Size::Single => (4, Lane::D),
        Size::Double => (8, Lane::Q),
    }
}

/// 幅 `width` の欄ごとに `each` を当てた 128 ビットの値。
///
/// # 契約
/// - 後: 欄 i が `each(a の欄 i, b の欄 i)` の値
///
/// 篩型で絞らない: 欄ごとのビット演算の組み立てで、入出力のビットは篩型に載らない
#[flux_rs::spec(fn(Lane, u128, u128, F) -> u128)]
pub(super) fn lanewise<F: Fn(u64, u64) -> u64>(width: Lane, a: u128, b: u128, each: F) -> u128 {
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
pub(super) const fn bits(op: Bits, a: u128, b: u128) -> u128 {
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
/// - 後: ビット i が欄 i の最上位のビットの値
///
/// 篩型で絞らない: ビットを集める演算で、値は篩型に載らない
#[flux_rs::spec(fn(Lane, u128) -> u32)]
pub(super) fn move_mask(width: Lane, value: u128) -> u32 {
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
/// - 後: `left` なら上へ、でなければ下へ `count` バイトずらした値
///
/// 篩型で絞らない: ずらしはビット演算で、値は篩型に載らない
#[flux_rs::spec(fn(bool, u128, u8) -> u128)]
pub(super) fn shift_bytes(left: bool, a: u128, count: u8) -> u128 {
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
pub(super) fn predicate(predicate: u8, order: Option<core::cmp::Ordering>) -> bool {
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
pub(super) const fn signaling(predicate: u8) -> bool {
    matches!(predicate & 7, 1 | 2 | 5 | 6)
}

/// 欄ごとの整数の二項演算。
///
/// # 契約
/// - 後: 幅 `width` の欄 `a`・`b` の演算 `op` の値 (欄の幅に切り詰める)
///
/// 篩型で絞らない: 欄の値は生のビットの並びで、切り詰めはビット演算 (結果は欄の幅に収まるが値は篩型に載らない)
#[flux_rs::spec(fn(Int, Lane, u64, u64) -> u64)]
pub(super) fn int(op: Int, width: Lane, a: u64, b: u64) -> u64 {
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
#[flux_rs::spec(fn(Shift, Lane, u64, u64) -> u64)]
pub(super) fn shift(op: Shift, width: Lane, a: u64, count: u64) -> u64 {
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
/// - 後: 欄幅 `width` で、`a` と `b` の `base` からの半分を交互に並べた値
///
/// 篩型で絞らない: 欄の並べ替えはビット演算で、値は篩型に載らない
#[flux_rs::spec(fn(Lane, u32, u128, u128) -> u128)]
fn unpack(width: Lane, base: u32, a: u128, b: u128) -> u128 {
    let mut value = 0u128;
    for index in 0..count(width) / 2 {
        value = with_lane(value, width, index.wrapping_mul(2), lane(a, width, base.wrapping_add(index)));
        value = with_lane(value, width, index.wrapping_mul(2).wrapping_add(1), lane(b, width, base.wrapping_add(index)));
    }
    value
}

/// 一つの値の欄を符号付きで飽和させ、狭い欄の `offset` から詰める。
///
/// # 契約
/// - 後: `value` の欄 `offset..` を `source` の欄を `min..=max` に飽和させた値で置き換えた値
///
/// 篩型で絞らない: 欄の詰め込みはビット演算で、値は篩型に載らない
#[flux_rs::spec(fn(u128, Lane, Lane, u32, u128, i64, i64) -> u128)]
fn pack_half(value: u128, width: Lane, narrow: Lane, offset: u32, source: u128, min: i64, max: i64) -> u128 {
    let mut packed = value;
    for index in 0..count(width) {
        let x = signed(width, lane(source, width, index)).clamp(min, max);
        packed = with_lane(packed, narrow, offset.wrapping_add(index), unsigned(narrow, x));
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
/// - 後: 演算 `op` の、一つ目 `a` と二つ目 `b` からの 128 ビットの結果
///
/// 篩型で絞らない: 欄の並べ替え・詰め込みはビット演算で、値は篩型に載らない
#[flux_rs::spec(fn(Mix, u128, u128) -> u128)]
pub(super) fn mix(op: Mix, a: u128, b: u128) -> u128 {
    match op {
        Mix::UnpackLow(width) => unpack(width, 0, a, b),
        Mix::UnpackHigh(width) => unpack(width, count(width) / 2, a, b),
        Mix::PackSigned(width) => {
            let narrow = narrower(width);
            let (min, max) = range(narrow);
            let low = pack_half(0, width, narrow, 0, a, min, max);
            pack_half(low, width, narrow, count(width), b, min, max)
        }
        Mix::PackUnsigned => {
            let low = pack_half(0, Lane::W, Lane::B, 0, a, 0, 0xFF);
            pack_half(low, Lane::W, Lane::B, 8, b, 0, 0xFF)
        }
        Mix::MulWide => {
            let mut value = 0u128;
            for index in 0..2 {
                value = with_lane(value, Lane::Q, index, lane(a, Lane::D, index.wrapping_mul(2)).wrapping_mul(lane(b, Lane::D, index.wrapping_mul(2))));
            }
            value
        }
        Mix::MulAdd => {
            let mut value = 0u128;
            for index in 0u32..4 {
                let sum = word_product(a, b, index.wrapping_mul(2)).wrapping_add(word_product(a, b, index.wrapping_mul(2).wrapping_add(1)));
                value = with_lane(value, Lane::D, index, unsigned(Lane::D, sum));
            }
            value
        }
        Mix::SumAbsDiff => with_lane(u128::from(byte_distance(a, b, 0)), Lane::Q, 1, byte_distance(a, b, 8)),
    }
}

/// 即値で欄を選ぶ並べ替え。
///
/// # 契約
/// - 後: 形 `kind` と即値 `order` で、一つ目 `a` と二つ目 `b` から選んだ 128 ビットの結果
///
/// 篩型で絞らない: 欄の選択は即値のビットを読むビット演算で、値は篩型に載らない
#[flux_rs::spec(fn(Shuffle, u8, u128, u128) -> u128)]
pub(super) fn shuffle(kind: Shuffle, order: u8, a: u128, b: u128) -> u128 {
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
mod tests {
    use super::*;

    /// 欄 `width` の並びが `expected` と言う (先頭から `expected` の数だけ)。
    fn expect_lanes(value: u128, width: Lane, expected: &[u64]) {
        for (index, want) in expected.iter().enumerate() {
            assert_eq!(lane(value, width, u32::try_from(index).unwrap_or(0)), *want, "lane {index}");
        }
    }

    /// 欄 `index` が `first + index` の値 (権の区別が付く値)。
    fn stepped(first: u8) -> u128 {
        let mut value = 0u128;
        for index in 0..16u32 {
            value |= u128::from(first.wrapping_add(u8::try_from(index).unwrap_or(0))) << index.wrapping_mul(8);
        }
        value
    }

    #[test]
    fn unpack_interleaves_the_lanes() {
        let a = stepped(0);
        let b = stepped(0x40);
        // 下: a・b の低い半分を交互に。
        expect_lanes(unpack(Lane::B, 0, a, b), Lane::B, &[0, 0x40, 1, 0x41, 2, 0x42, 3, 0x43, 4, 0x44, 5, 0x45, 6, 0x46, 7, 0x47]);
        // 上 (base 8): 高い半分を交互に。
        expect_lanes(unpack(Lane::B, 8, a, b), Lane::B, &[8, 0x48, 9, 0x49, 10, 0x4A, 11, 0x4B, 12, 0x4C, 13, 0x4D, 14, 0x4E, 15, 0x4F]);
        // 32 ビットの欄でも同じ規則。
        expect_lanes(unpack(Lane::D, 0, a, b), Lane::D, &[0x0302_0100, 0x4342_4140, 0x0706_0504, 0x4746_4544]);
    }

    #[test]
    fn pack_half_saturates_and_packs() {
        // 幅 W の欄を符号付きで B に飽和させる: 範囲の外は両端に寄る。
        let mut source = 0u128;
        let values = [0x0000u64, 0x007F, 0x0080, 0xFF80, 0x00FF, 0xFF00, 0x0001, 0xFFFF];
        for (index, x) in values.into_iter().enumerate() {
            source = with_lane(source, Lane::W, u32::try_from(index).unwrap_or(0), x);
        }
        // 0→0, 0x7F→0x7F, 0x80→0x7F (飽和), -0x80→-0x80, 0xFF→0x7F (飽和), -0x100→-0x80 (飽和), 1→1, -1→-1
        expect_lanes(pack_half(0, Lane::W, Lane::B, 0, source, -0x80, 0x7F), Lane::B, &[0, 0x7F, 0x7F, 0x80, 0x7F, 0x80, 1, 0xFF, 0, 0, 0, 0, 0, 0, 0, 0]);
    }

    #[test]
    fn byte_distance_sums_the_absolute_differences() {
        let a = stepped(0);
        let b = stepped(3);
        // 全部で 3 ずつ違うので 8 個で 24。
        assert_eq!(byte_distance(a, b, 0), 24);
        assert_eq!(byte_distance(0, 0, 0), 0);
        // 絶対値: 逆でも同じ。
        assert_eq!(byte_distance(b, a, 0), 24);
    }

    #[test]
    fn mix_computes_each_operation() {
        let a = stepped(0);
        let b = stepped(0x40);
        assert_eq!(mix(Mix::UnpackLow(Lane::B), a, b), unpack(Lane::B, 0, a, b));
        assert_eq!(mix(Mix::UnpackHigh(Lane::B), a, b), unpack(Lane::B, 8, a, b));
        // SumAbsDiff: 低い 8 バイトの和は欄 0 に、高い 8 バイトの和は欄 1 に (Q の欄)。
        expect_lanes(mix(Mix::SumAbsDiff, a, a), Lane::Q, &[0, 0]);
        expect_lanes(mix(Mix::SumAbsDiff, a, b), Lane::Q, &[512, 512]);
        // MulWide: 偶数の D の欄どうしの積が Q に並ぶ。
        expect_lanes(mix(Mix::MulWide, with_lane(0, Lane::D, 0, 3), with_lane(0, Lane::D, 0, 7)), Lane::Q, &[21, 0]);
    }

    #[test]
    fn shuffle_picks_the_lanes_the_order_says() {
        let a = stepped(0);
        let b = stepped(0x40);
        // Doubles: 即値の下位ビットが a の Q を、次が b の Q を選ぶ。
        expect_lanes(shuffle(Shuffle::Doubles, 0, a, b), Lane::Q, &[lane(a, Lane::Q, 0), lane(b, Lane::Q, 0)]);
        expect_lanes(shuffle(Shuffle::Doubles, 3, a, b), Lane::Q, &[lane(a, Lane::Q, 1), lane(b, Lane::Q, 1)]);
        expect_lanes(shuffle(Shuffle::Doubles, 2, a, b), Lane::Q, &[lane(a, Lane::Q, 0), lane(b, Lane::Q, 1)]);
        // Singles: 2 ビットずつが D の欄を選び、低い 2 つは a から、高い 2 つは b から。
        expect_lanes(shuffle(Shuffle::Singles, 0b11_10_01_00, a, b), Lane::D, &[lane(a, Lane::D, 0), lane(a, Lane::D, 1), lane(b, Lane::D, 2), lane(b, Lane::D, 3)]);
        // Dwords: 全て b から選ぶ。
        expect_lanes(shuffle(Shuffle::Dwords, 0b00_11_10_01, a, b), Lane::D, &[lane(b, Lane::D, 1), lane(b, Lane::D, 2), lane(b, Lane::D, 3), lane(b, Lane::D, 0)]);
        // LowWords は低い半分だけ並べ替えて高い半分はそのまま、HighWords は逆。
        let low = shuffle(Shuffle::LowWords, 0b11_10_01_00, a, b);
        expect_lanes(low, Lane::W, &[lane(b, Lane::W, 0), lane(b, Lane::W, 1), lane(b, Lane::W, 2), lane(b, Lane::W, 3), lane(b, Lane::W, 4), lane(b, Lane::W, 5), lane(b, Lane::W, 6), lane(b, Lane::W, 7)]);
        let high = shuffle(Shuffle::HighWords, 0b11_10_01_00, a, b);
        expect_lanes(high, Lane::W, &[lane(b, Lane::W, 0), lane(b, Lane::W, 1), lane(b, Lane::W, 2), lane(b, Lane::W, 3), lane(b, Lane::W, 4), lane(b, Lane::W, 5), lane(b, Lane::W, 6), lane(b, Lane::W, 7)]);
        assert_eq!(lane(high, Lane::W, 4), lane(b, Lane::W, 4));
    }
}
