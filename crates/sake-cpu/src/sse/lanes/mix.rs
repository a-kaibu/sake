//! 要素を広げる、詰める、並べ替える演算。

use crate::inst::sse::{Lane, Mix, Shuffle};
use super::{Span, half_count, lane, lanes_in, narrower, range, signed, unsigned, with_lane};

/// 16 ビットの欄 `at` どうしの符号付きの積 (PMADDWD)。
pub(super) fn word_product(a: u128, b: u128, at: u32) -> i64 {
    signed(Lane::W, lane(a, Lane::W, at)).wrapping_mul(signed(Lane::W, lane(b, Lane::W, at)))
}

/// 二つの値の下半分か上半分の欄を交互に並べる (PUNPCKL*/PUNPCKH*)。
pub(super) fn unpack(width: Lane, span: Span, base: u32, a: u128, b: u128) -> u128 {
    let mut value = 0u128;
    for index in 0..half_count(width, span) {
        value = with_lane(value, width, index.wrapping_mul(2), lane(a, width, base.wrapping_add(index)));
        value = with_lane(value, width, index.wrapping_mul(2).wrapping_add(1), lane(b, width, base.wrapping_add(index)));
    }
    value
}

/// 二つの値の欄を符号付きで飽和させ、狭い欄に詰める (PACKSS*/PACKUSWB)。
pub(super) fn pack(width: Lane, span: Span, narrow: Lane, a: u128, b: u128, min: i64, max: i64) -> u128 {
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
pub(super) fn byte_distance(a: u128, b: u128, first: u32) -> u64 {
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
pub(crate) const fn narrow_to(span: Span, value: u128) -> u128 {
    match span {
        Span::Xmm => value,
        Span::Mm => value & 0xFFFF_FFFF_FFFF_FFFF,
    }
}

/// 即値で欄を選ぶ並べ替え。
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
