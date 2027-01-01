//! SSSE3 と SSE4.1 の整数の命令の計算 (状態に触れない)。

use sake_isa::Operands;
use sake_num::Clamped as _;

use crate::alu::Update;
use crate::inst::sse::{Blend, Choice, Combine, Element, Extended, Lane, Pair, Widening};

use crate::state::{Flags, Masked};

use super::aes;
use super::lanes::{count, lane, lanewise, signed, with_lane};

/// 欄の幅。
const fn element(width: Element) -> Lane {
    match width {
        Element::Byte => Lane::B,
        Element::Word => Lane::W,
        Element::Dword => Lane::D,
    }
}

/// 読む欄の幅と書く欄の幅。
const fn widths(widening: Widening) -> (Lane, Lane) {
    match widening {
        Widening::ByteToWord => (Lane::B, Lane::W),
        Widening::ByteToDword => (Lane::B, Lane::D),
        Widening::ByteToQword => (Lane::B, Lane::Q),
        Widening::WordToDword => (Lane::W, Lane::D),
        Widening::WordToQword => (Lane::W, Lane::Q),
        Widening::DwordToQword => (Lane::D, Lane::Q),
    }
}

/// 符号つきの値を欄のビットに (上は [`with_lane`] が切り捨てる)。
const fn raw(value: i64) -> u64 {
    u64::from_le_bytes(value.to_le_bytes())
}

/// 符号つきの 16 ビットの範囲に収めた値のビット。
fn saturated_word(value: i64) -> u64 {
    raw(value.clamp(-0x8000, 0x7FFF))
}

/// 欄 `index` ごとに `each` の値を置いた 128 ビット。
fn each<F: Fn(u32) -> u64>(width: Lane, value: F) -> u128 {
    (0..count(width)).fold(0, |all, index| with_lane(all, width, index, value(index)))
}

/// 隣り合う欄の組を `combine` する。下半分は一つ目、上半分は二つ目の組から。
fn horizontal<F: Fn(i64, i64) -> u64>(width: Lane, operands: Operands<u128>, combine: F) -> u128 {
    let half = count(width) / 2;
    each(width, |index| {
        let (source, pair) = match index.checked_sub(half) {
            None => (operands.a, index),
            Some(pair) => (operands.b, pair),
        };
        let low = pair.wrapping_mul(2);
        combine(signed(width, lane(source, width, low)), signed(width, lane(source, width, low.wrapping_add(1))))
    })
}

impl Combine {
    /// 二つの符号つきの値の和か差 (欄の値なので 64 ビットは越えない)。
    const fn of(self, low: i64, high: i64) -> i64 {
        match self {
            Combine::Add => low.wrapping_add(high),
            Combine::Subtract => low.wrapping_sub(high),
        }
    }
}

/// PHMINPOSUW。
fn min_position(source: u128) -> u128 {
    let (value, index) = (1..8).fold((lane(source, Lane::W, 0), 0), |best, index| {
        let word = lane(source, Lane::W, index);
        if word < best.0 { (word, index) } else { best }
    });
    u128::from(value) | (u128::from(index) << 16)
}

/// MPSADBW。即値のビット 2 は一つ目の始めの位置 (0 か 4)、下位 2 ビットは二つ目の 4 バイトの組。
fn sums_of_differences(operands: Operands<u128>, control: u8) -> u128 {
    let first = u32::from(control & 4);
    let second = u32::from(control & 3).wrapping_mul(4);
    each(Lane::W, |index| {
        (0..4).fold(0, |sum: u64, at| {
            let a = lane(operands.a, Lane::B, first.wrapping_add(index).wrapping_add(at));
            let b = lane(operands.b, Lane::B, second.wrapping_add(at));
            sum.wrapping_add(a.abs_diff(b))
        })
    })
}

/// INSERTPS。
fn insert_single(operands: Operands<u128>, control: u8) -> u128 {
    let value = lane(operands.b, Lane::D, u32::from(control >> 6));
    let placed = with_lane(operands.a, Lane::D, u32::from(control >> 4 & 3), value);
    each(Lane::D, |index| if control.unbounded_shr(index) & 1 == 0 { lane(placed, Lane::D, index) } else { 0 })
}

/// PTEST のフラグ。
///
/// # 契約
/// - 後: 二つの論理積が 0 なら ZF、一つ目の否定と二つ目の論理積が 0 なら CF を立て、OF・SF・AF・PF を 0 にする更新 @test(random_instructions_match_the_cpu) @test(testing_bits_sets_only_zero_and_carry)
#[must_use]
pub const fn test_bits(Operands { a, b }: Operands<u128>) -> Update {
    let zero = if a & b == 0 { Flags::ZF } else { 0 };
    let carry = if !a & b == 0 { Flags::CF } else { 0 };
    Update::new(Masked { mask: Flags::STATUS, value: zero | carry }, 0)
}

impl Choice {
    /// `mask` の欄の最上位のビットが立つ欄は二つ目から、他は一つ目から取る。
    ///
    /// # 契約
    /// - 後: PBLENDVB・BLENDVPS・BLENDVPD の結果 @test(random_instructions_match_the_cpu) @test(blends_by_sign_follow_the_mask)
    #[must_use]
    pub fn by_sign(self, operands: Operands<u128>, mask: u128) -> u128 {
        let width = match self {
            Choice::Bytes => Lane::B,
            Choice::Singles => Lane::D,
            Choice::Doubles => Lane::Q,
        };
        each(width, |index| {
            let negative = signed(width, lane(mask, width, index)) < 0;
            lane(if negative { operands.b } else { operands.a }, width, index)
        })
    }
}

impl Extended {
    /// 演算をオペランドに当てた値。
    ///
    /// # 契約
    /// - 後: 一つ目のオペランドのレジスタに書く値 (実 CPU の SSSE3・SSE4.1 と同じ) @test(random_instructions_match_the_cpu) @test(blends_take_each_lane_from_one_operand) @test(alignment_reads_the_joined_operands)
    #[must_use]
    pub fn apply(self, operands: Operands<u128>) -> u128 {
        let Operands { a, b } = operands;
        match self {
            Extended::ShuffleBytes => each(Lane::B, |index| {
                let from = lane(b, Lane::B, index);
                if from & 0x80 == 0 { lane(a, Lane::B, u32::clamped(from & 15)) } else { 0 }
            }),
            Extended::Horizontal(combine, pair) => {
                let width = match pair {
                    Pair::Word => Lane::W,
                    Pair::Dword => Lane::D,
                };
                horizontal(width, operands, |low, high| raw(combine.of(low, high)))
            }
            Extended::HorizontalSaturating(combine) => horizontal(Lane::W, operands, |low, high| saturated_word(combine.of(low, high))),
            Extended::MulAddBytes => each(Lane::W, |index| {
                let product = |at: u32| i64::clamped(lane(a, Lane::B, at)).wrapping_mul(signed(Lane::B, lane(b, Lane::B, at)));
                let low = index.wrapping_mul(2);
                saturated_word(product(low).wrapping_add(product(low.wrapping_add(1))))
            }),
            Extended::Sign(width) => {
                let width = element(width);
                lanewise(width, Operands { a, b }, |x, y| match signed(width, y) {
                    0 => 0,
                    negative if negative < 0 => 0u64.wrapping_sub(x),
                    _ => x,
                })
            }
            Extended::MulHighRounded => lanewise(Lane::W, Operands { a, b }, |x, y| {
                let product = signed(Lane::W, x).wrapping_mul(signed(Lane::W, y));
                raw((product >> 14).wrapping_add(1) >> 1)
            }),
            Extended::Absolute(width) => {
                let width = element(width);
                lanewise(width, Operands { a: b, b: 0 }, |x, _| signed(width, x).unsigned_abs())
            }
            Extended::AlignRight(bytes) => {
                let by = u32::from(bytes).saturating_mul(8);
                // 下の値からはみ出さずに残る部分と、上の値から降りてくる部分。
                match by.checked_sub(128) {
                    Some(beyond) => a.unbounded_shr(beyond),
                    None if by == 0 => b,
                    None => b.unbounded_shr(by) | a.unbounded_shl(128u32.saturating_sub(by)),
                }
            }
            Extended::SignExtend(widening) => {
                let (from, to) = widths(widening);
                each(to, |index| raw(signed(from, lane(b, from, index))))
            }
            Extended::ZeroExtend(widening) => {
                let (from, to) = widths(widening);
                each(to, |index| lane(b, from, index))
            }
            Extended::MulWideSigned => each(Lane::Q, |index| {
                let at = index.wrapping_mul(2);
                raw(signed(Lane::D, lane(a, Lane::D, at)).wrapping_mul(signed(Lane::D, lane(b, Lane::D, at))))
            }),
            Extended::PackUnsignedWords => each(Lane::W, |index| {
                let (source, at) = match index.checked_sub(4) {
                    None => (a, index),
                    Some(at) => (b, at),
                };
                raw(signed(Lane::D, lane(source, Lane::D, at)).clamp(0, 0xFFFF))
            }),
            Extended::MinPosition => min_position(b),
            Extended::Blend(blend, select) => {
                let width = match blend {
                    Blend::Singles => Lane::D,
                    Blend::Doubles => Lane::Q,
                    Blend::Words => Lane::W,
                };
                each(width, |index| lane(if select.unbounded_shr(index) & 1 == 0 { a } else { b }, width, index))
            }
            Extended::SumsOfDifferences(control) => sums_of_differences(operands, control),
            Extended::InsertSingle(control) => insert_single(operands, control),
            Extended::AesRound { decrypting, last } => aes::round(a, b, decrypting, last),
            Extended::AesInverseMix => aes::inverse_mix(b),
            Extended::AesKeyAssist(constant) => aes::key_assist(b, constant),
            Extended::CarrylessMultiply(select) => aes::carryless_product(a, b, select),
        }
    }
}
