//! 二つの 128 ビットの値から一つを作る命令 ([`Binary`]) の計算。オペランドをどこから読むかは使い手が決める
//! (32 ビットの sake-cpu と 64 ビットの sake-x64 の実行器、SSA の評価が同じ計算を使う)。

use core::cmp::Ordering;

use crate::alu::{Update, low32};
use crate::f80::Exceptions;
use crate::ieee::{self, Ieee, IntWidth, Mode, Size};
use crate::inst::sse::{Binary, Convert, Lane, Lanes};
use crate::state::Flags;

use super::lanes::{Span, bits, int, lane, lanewise, mix, predicate, shape, shift, shuffle, signaling, width, with_lane};
use super::{Mxcsr, float};

/// 欄の数 `count` までの結果。
///
/// # 契約
/// - 前: `count` は 4 以下 @flux
/// - 後: `results` の先頭の `count` 個 @flux
#[flux_rs::spec(fn(&[Ieee; 4], count: u32{count <= 4}) -> &[Ieee][count])]
pub(crate) fn first(results: &[Ieee; 4], count: u32) -> &[Ieee] {
    // `split_at` の篩型は前半の長さを繋ぐ (`get` の篩型は切れ端の長さを繋がない)。
    results.split_at(crate::u32_to_usize(count)).0
}

/// 変換 `kind` を、一つ目のオペランド `old` と読んだ値 `b` に当てる (MMX の変換の命令も使う)。
///
/// # 契約
/// - 後: (書く値、欄ごとの結果、結果の欄の数)。CVTSS2SD・CVTSD2SS は上の欄を `old` のまま、他は書かない欄を 0 @test(sse_instructions_match_the_cpu) @test(mmx_instructions_match_the_cpu)
///
/// 篩型で絞らない: 欄の値は生のビットの並びで、添字・長さには使わない
#[flux_rs::spec(fn(Convert, u128, u128, Mode) -> (u128, [Ieee; 4], u32{v: v <= 4}))]
pub(crate) fn converted(kind: Convert, old: u128, b: u128, mode: Mode) -> (u128, [Ieee; 4], u32) {
    let to_int = |size: Size, bits: u64, truncate: bool| {
        let (value, raised) = ieee::to_int(size, bits, mode, truncate, IntWidth::Dword);
        Ieee::exact(value, raised)
    };
    let from_int = |size: Size, bits: u64| ieee::from_int(size, i64::from(i32::from_ne_bytes(low32(bits).to_ne_bytes())), mode);
    let mut results = [Ieee::exact(0, Exceptions::NONE); 4];
    // (結果の欄の数、読む欄の幅、書く欄の幅、上の欄を残すか)
    let (count, from_bits, to_bits, keep): (u32, Lane, Lane, bool) = match kind {
        Convert::Scalar(Size::Single) => (1, Lane::D, Lane::Q, true),
        Convert::Scalar(Size::Double) => (1, Lane::Q, Lane::D, true),
        Convert::Packed(Size::Single) | Convert::IntsToDoubles => (2, Lane::D, Lane::Q, false),
        Convert::Packed(Size::Double) | Convert::DoublesToInts(_) => (2, Lane::Q, Lane::D, false),
        Convert::IntsToSingles | Convert::SinglesToInts(_) => (4, Lane::D, Lane::D, false),
    };
    let mut value = if keep { old } else { 0 };
    for (index, result) in (0..count).zip(results.iter_mut()) {
        let x = lane(b, from_bits, index);
        *result = match kind {
            Convert::Scalar(size) | Convert::Packed(size) => {
                let to = match size {
                    Size::Single => Size::Double,
                    Size::Double => Size::Single,
                };
                ieee::convert(size, to, x, mode)
            }
            Convert::IntsToSingles => from_int(Size::Single, x),
            Convert::IntsToDoubles => from_int(Size::Double, x),
            Convert::SinglesToInts(truncate) => to_int(Size::Single, x, truncate),
            Convert::DoublesToInts(truncate) => to_int(Size::Double, x, truncate),
        };
        value = with_lane(value, to_bits, index, result.bits);
    }
    (value, results, count)
}

impl Mxcsr {
    /// 浮動小数点の欄ごとに `each` (欄の結果と書く値) を当てる。
    ///
    /// # 契約
    /// - 拒む: 隠していない例外があれば、その例外 (フラグは立てた後)
    /// - 後: 計算した欄を `each` の書く値に、他の欄を `a` のままにした値
    /// - 変える: self
    /// - 失敗: 変えうる self — 起きた例外のフラグは立つ
    ///
    /// 篩型で絞らない: 欄の値は生のビットの並びで、添字・長さには使わない
    #[flux_rs::spec(fn(&mut Self, Lanes, u128, u128, F) -> Result<u128, Exceptions>)]
    fn each_lane<F: Fn(u64, u64) -> (Ieee, u64)>(&mut self, lanes: Lanes, a: u128, b: u128, each: F) -> Result<u128, Exceptions> {
        let (count, bits) = shape(lanes);
        let mut value = a;
        let mut results = [Ieee::exact(0, Exceptions::NONE); 4];
        for (index, result) in (0..count).zip(results.iter_mut()) {
            let (outcome, written) = each(lane(a, bits, index), lane(b, bits, index));
            *result = outcome;
            value = with_lane(value, bits, index, written);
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
    /// - 変える: self
    /// - 失敗: 変えうる self — #XM でも起きた例外のフラグは立つ @test(sse_unmasked_exceptions_match_the_cpu)
    ///
    /// 篩型で絞らない: XMM の値は生のビットの並び
    #[flux_rs::spec(fn(&mut Self, Binary, u128, u128) -> Result<u128, Exceptions>)]
    pub fn binary(&mut self, op: Binary, a: u128, b: u128) -> Result<u128, Exceptions> {
        let mode = self.mode();
        Ok(match op {
            Binary::Float(op, lanes) => self.each_lane(lanes, a, b, |x, y| {
                let result = float(op, lanes.size(), x, y, mode);
                (result, result.bits)
            })?,
            Binary::Compare(which, lanes) => self.each_lane(lanes, a, b, |x, y| {
                let (order, raised) = ieee::compare(lanes.size(), x, y, signaling(which), mode.daz);
                (Ieee::exact(0, raised), if predicate(which, order) { u64::MAX } else { 0 })
            })?,
            Binary::Convert(kind) => {
                let (value, results, count) = converted(kind, a, b, mode);
                self.settle(first(&results, count))?;
                value
            }
            Binary::Bits(op) => bits(op, a, b),
            Binary::Int(op, size) => lanewise(size, a, b, |x, y| int(op, size, x, y)),
            Binary::Mix(op) => mix(op, Span::Xmm, a, b),
            Binary::Shift(op, size) => {
                let count = lane(b, Lane::Q, 0);
                lanewise(size, a, 0, |x, _| shift(op, size, x, count))
            }
            Binary::Shuffle(kind, order) => shuffle(kind, order, a, b),
        })
    }

    /// 最下位の欄を比べた順のフラグ (COMISS・COMISD は `signaling`、UCOMISS・UCOMISD は偽)。
    ///
    /// # 契約
    /// - 拒む: 隠していない例外があれば、その例外 (#XM。フラグは立てた後)
    /// - 後: 起きた例外を MXCSR のフラグへ足し、順序が無ければ ZF・PF・CF、小さければ CF、等しければ ZF だけを立てる (OF・SF・AF は 0) 更新を返す @test(sse_instructions_match_the_cpu) @test(random_instructions_match_the_cpu)
    /// - 変える: self
    /// - 失敗: 変えうる self — #XM でも起きた例外のフラグは立つ @test(sse_unmasked_exceptions_match_the_cpu)
    ///
    /// 篩型で絞らない: XMM の値は生のビットの並び
    #[flux_rs::spec(fn(&mut Self, Size, bool, u128, u128) -> Result<Update, Exceptions>)]
    pub fn compare_flags(&mut self, size: Size, signaling: bool, a: u128, b: u128) -> Result<Update, Exceptions> {
        let bits = width(size).1;
        let (order, raised) = ieee::compare(size, lane(a, bits, 0), lane(b, bits, 0), signaling, self.mode().daz);
        self.settle(&[Ieee::exact(0, raised)])?;
        let value = match order {
            None => Flags::ZF | Flags::PF | Flags::CF,
            Some(Ordering::Less) => Flags::CF,
            Some(Ordering::Equal) => Flags::ZF,
            Some(Ordering::Greater) => 0,
        };
        Ok(Update::new(Flags::STATUS, value, 0))
    }
}
