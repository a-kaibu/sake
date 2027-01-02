//! 二つの 128 ビットの値から一つを作る命令 ([`Binary`]) の計算。オペランドをどこから読むかは使い手が決める
//! (32 ビットの sake-cpu と 64 ビットの sake-x64 の実行器、SSA の評価が同じ計算を使う)。

use sake_isa::{Operands, Fraction};
use core::cmp::Ordering;

use crate::alu::{Turns, Update, low32};
use crate::f80::Exceptions;
use crate::ieee::{self, Ieee, IntWidth, Mode, Size};
use crate::inst::sse::{Binary, Convert, Lane, Lanes};
use crate::state::{Flags, Masked};

use super::lanes::{Span, bits, int, lane, lanewise, mix, shape, shift, shuffle, width, with_lane};
use super::{Mxcsr, float};

/// 欄の数 `count` までの結果。
#[flux_rs::spec(fn(&[Ieee; 4], count: u32{count <= 4}) -> &[Ieee][count])]
pub(crate) fn first(results: &[Ieee; 4], count: u32) -> &[Ieee] {
    // `split_at` の篩型は前半の長さを繋ぐ (`get` の篩型は切れ端の長さを繋がない)。
    results.split_at(crate::u32_to_usize(count)).0
}

/// 変換 `kind` を MXCSR の制御 `mode` で、読んだ値 `b` に当てる (MMX の変換の命令も使う)。
///
/// # 契約
/// - 後: (書く値、欄ごとの結果、結果の欄の数)。書かない欄は 0 @test(sse_instructions_match_the_cpu) @test(mmx_instructions_match_the_cpu)
#[flux_rs::spec(fn(Convert, u128, Mode) -> (u128, [Ieee; 4], u32{v: v <= 4}))]
pub(crate) fn converted(kind: Convert, b: u128, mode: Mode) -> (u128, [Ieee; 4], u32) {
    let to_int = |size: Size, bits: u64, fraction: Fraction| {
        let (value, raised) = ieee::to_int(size, bits, mode, fraction, IntWidth::Dword);
        Ieee::exact(value, raised)
    };
    let from_int = |size: Size, bits: u64| ieee::from_int(size, i64::from(i32::from_ne_bytes(low32(bits).to_ne_bytes())), mode);
    let mut results = [Ieee::exact(0, Exceptions::NONE); 4];
    // (結果の欄の数、読む欄の幅、書く欄の幅)
    let (count, from_bits, to_bits): (u32, Lane, Lane) = match kind {
        Convert::Packed(Size::Single) | Convert::IntsToDoubles => (2, Lane::D, Lane::Q),
        Convert::Packed(Size::Double) | Convert::DoublesToInts(_) => (2, Lane::Q, Lane::D),
        Convert::IntsToSingles | Convert::SinglesToInts(_) => (4, Lane::D, Lane::D),
    };
    let mut value = 0;
    for (index, result) in (0..count).zip(results.iter_mut()) {
        let x = lane(b, from_bits, index);
        *result = match kind {
            Convert::Packed(size) => ieee::convert(size, size.other(), x, mode),
            Convert::IntsToSingles => from_int(Size::Single, x),
            Convert::IntsToDoubles => from_int(Size::Double, x),
            Convert::SinglesToInts(fraction) => to_int(Size::Single, x, fraction),
            Convert::DoublesToInts(fraction) => to_int(Size::Double, x, fraction),
        };
        value = with_lane(value, to_bits, index, result.bits);
    }
    (value, results, count)
}

impl Mxcsr {
    /// 浮動小数点の欄ごとに `each` (欄の結果) を当てる。
    #[flux_rs::spec(fn(&mut Self, Lanes, u128, u128, F) -> Result<u128, Exceptions>)]
    pub(super) fn each_lane<F: Fn(u64, u64) -> Ieee>(&mut self, lanes: Lanes, a: u128, b: u128, each: F) -> Result<u128, Exceptions> {
        let (count, bits) = shape(lanes);
        let mut value = a;
        let mut results = [Ieee::exact(0, Exceptions::NONE); 4];
        for (index, result) in (0..count).zip(results.iter_mut()) {
            *result = each(lane(a, bits, index), lane(b, bits, index));
            value = with_lane(value, bits, index, result.bits);
        }
        self.settle(first(&results, count))?;
        Ok(value)
    }

    /// 命令 `op` を、一つ目のオペランド `a` と二つ目のオペランド `b` に当てる。メモリから読んだ短いオペランドは上を 0 にして渡す。
    ///
    /// # 契約
    /// - 前: RCP・RSQRT は単精度 @caller
    /// - 拒む: 隠していない浮動小数点の例外があれば、その例外 (#XM。フラグは立てた後)
    /// - 後: 起きた例外をフラグへ足し、一つ目のオペランドのレジスタに書く値を返す @test(sse_instructions_match_the_cpu) @test(random_instructions_match_the_cpu)
    /// - 失敗: 変えうる self — #XM でも起きた例外のフラグは立つ @test(sse_unmasked_exceptions_match_the_cpu)
    #[flux_rs::spec(fn(&mut Self, Binary, Operands<u128>) -> Result<u128, Exceptions>)]
    pub fn binary(&mut self, op: Binary, Operands { a, b }: Operands<u128>) -> Result<u128, Exceptions> {
        let mode = self.mode();
        Ok(match op {
            Binary::Float(op, lanes) => self.each_lane(lanes, a, b, |x, y| float(op, lanes.size(), Operands { a: x, b: y }, mode))?,
            Binary::Resize(from) => {
                let result = ieee::convert(from, from.other(), lane(b, width(from).1, 0), mode);
                self.settle(&[result])?;
                with_lane(a, width(from.other()).1, 0, result.bits)
            }
            Binary::Convert(kind) => {
                let (value, results, count) = converted(kind, b, mode);
                self.settle(first(&results, count))?;
                value
            }
            Binary::Bits(op) => bits(op, a, b),
            Binary::Int(op, size) => lanewise(size, Operands { a, b }, |x, y| int(op, size, Operands { a: x, b: y })),
            Binary::Mix(op) => mix(op, Span::Xmm, a, b),
            Binary::Shift(op, size) => {
                let count = lane(b, Lane::Q, 0);
                lanewise(size, Operands { a, b: 0 }, |x, _| shift(op, size, x, Turns(count)))
            }
            Binary::Shuffle(kind, order) => shuffle(kind, order, a, b),
            Binary::Sse3(op) => self.sse3(op, Operands { a, b })?,
        })
    }

    /// 最下位の欄を比べた順のフラグ (COMISS・COMISD は `signaling`、UCOMISS・UCOMISD は偽)。
    ///
    /// # 契約
    /// - 拒む: 隠していない例外があれば、その例外 (#XM。フラグは立てた後)
    /// - 後: 起きた例外を MXCSR のフラグへ足し、順序が無ければ ZF・PF・CF、小さければ CF、等しければ ZF だけを立てる (OF・SF・AF は 0) 更新を返す @test(sse_instructions_match_the_cpu) @test(random_instructions_match_the_cpu)
    /// - 失敗: 変えうる self — #XM でも起きた例外のフラグは立つ @test(sse_unmasked_exceptions_match_the_cpu)
    #[flux_rs::spec(fn(&mut Self, Size, bool, Operands<u128>) -> Result<Update, Exceptions>)]
    pub fn compare_flags(&mut self, size: Size, signaling: bool, Operands { a, b }: Operands<u128>) -> Result<Update, Exceptions> {
        let bits = width(size).1;
        let (order, raised) = ieee::compare(size, Operands { a: lane(a, bits, 0), b: lane(b, bits, 0) }, signaling, self.mode());
        self.settle(&[Ieee::exact(0, raised)])?;
        let value = match order {
            None => Flags::ZF | Flags::PF | Flags::CF,
            Some(Ordering::Less) => Flags::CF,
            Some(Ordering::Equal) => Flags::ZF,
            Some(Ordering::Greater) => 0,
        };
        Ok(Update::new(Masked { mask: Flags::STATUS, value }, 0))
    }
}
