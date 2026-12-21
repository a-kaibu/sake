//! SSE・SSE2 の浮動小数点の演算・比較・変換と、欄ごとのシフト。

use crate::alu::Update;
use crate::f80::Exceptions;
use crate::ieee::{self, Ieee, Size};
use crate::inst::sse::{Convert, Count, Float, Lane, Lanes, Shift, Xmm};
use crate::inst::Place;
use crate::state::{Flags, RegBits, RegRef, Width};

use super::lanes::{lane, predicate, shape, shift, signaling, width, with_lane};
use crate::exec::{Bus, Ctx, Done, Exit};

/// 欄の数 `count` までの結果。
///
/// # 契約
/// - 前: `count` は 4 以下 @flux
/// - 後: `results` の先頭の `count` 個 @flux
#[flux_rs::spec(fn(&[Ieee; 4], count: u32{count <= 4}) -> &[Ieee][count])]
pub(super) fn first(results: &[Ieee; 4], count: u32) -> &[Ieee] {
    // `split_at` の篩型は前半の長さを繋ぐ (`get` の篩型は切れ端の長さを繋がない)。
    results.split_at(crate::u32_to_usize(count)).0
}

/// 変換 `kind` がメモリから読むバイト数 (16 なら 16 に揃った番地を求める)。
///
/// # 契約
/// - 後: CVTSS2SD は 4、CVTSD2SS・CVTPS2PD・CVTDQ2PD は 8、他は 16 @test(sse_instructions_match_the_cpu)
#[flux_rs::spec(fn(Convert) -> u8{v: v <= 16})]
const fn convert_bytes(kind: Convert) -> u8 {
    match kind {
        Convert::Scalar(Size::Single) => 4,
        Convert::Scalar(Size::Double) | Convert::Packed(Size::Single) | Convert::IntsToDoubles => 8,
        Convert::Packed(Size::Double) | Convert::DoublesToInts(_) | Convert::IntsToSingles | Convert::SinglesToInts(_) => 16,
    }
}

impl<B: Bus> Ctx<'_, B> {
    /// 浮動小数点の欄ごとに `each` (欄の結果と書く値) を当てる。
    ///
    /// # 契約
    /// - 拒む: パックのメモリのオペランドが揃っていなければ #GP、読めなければ `Fault`、隠していない例外は #XM
    /// - 後: 計算した欄を `each` の書く値に、他の欄を一つ目のオペランドのままにした値を `dst` へ書いた
    /// - 変える: self.sse, self.bus
    /// - 失敗: 変えうる self.sse, self.bus — #XM でも MXCSR のフラグは立つ。Bus の実装は失敗の理由を控えてよい
    ///
    /// 篩型で絞らない: 欄の値は生のビットの並びで、添字・長さには使わない
    #[flux_rs::spec(fn(&mut Self, Lanes, RegBits, Xmm, F) -> Result<Done, Exit>)]
    fn each_lane<F: Fn(u64, u64) -> (Ieee, u64)>(&mut self, lanes: Lanes, dst: RegBits, src: Xmm, each: F) -> Result<Done, Exit> {
        let a = self.old.sse.reg(dst);
        let b = self.xmm(src, lanes.bytes(), lanes.bytes() == 16)?;
        let (count, bits) = shape(lanes);
        let mut value = a;
        let mut results = [Ieee::exact(0, Exceptions::NONE); 4];
        for (index, result) in (0..count).zip(results.iter_mut()) {
            let (outcome, written) = each(lane(a, bits, index), lane(b, bits, index));
            *result = outcome;
            value = with_lane(value, bits, index, written);
        }
        self.settle_into(dst, value, first(&results, count))
    }

    /// 浮動小数点の演算を欄ごとに行う。
    ///
    /// # 契約
    /// - 前: RCP・RSQRT は単精度 @caller
    /// - 拒む: パックのメモリのオペランドが揃っていなければ #GP、読めなければ `Fault`、隠していない例外は #XM
    /// - 後: 計算した欄を結果に、他の欄を一つ目のオペランドのままにした値を `dst` へ書いた
    /// - 変える: self
    /// - 失敗: 変えうる self.sse, self.bus — #XM でも MXCSR のフラグは立つ。Bus の実装は失敗の理由を控えてよい
    pub(super) fn float_lanes(&mut self, op: Float, lanes: Lanes, dst: RegBits, src: Xmm) -> Result<Done, Exit> {
        if let Lanes::Ss | Lanes::Sd = lanes {
            // スカラーは SSA の評価と同じ Sse::scalar を通す。
            let (bytes, bits) = width(lanes.size());
            let b = lane(self.xmm(src, bytes, false)?, bits, 0);
            self.simd().scalar(op, lanes.size(), dst, b).map_err(super::simd_error)?;
            return Ok(Done::NOTHING);
        }
        // パックも SSA の評価と同じ Sse::packed を通す。
        let b = self.xmm(src, 16, true)?;
        self.simd().packed(op, lanes.size(), dst, b).map_err(super::simd_error)?;
        Ok(Done::NOTHING)
    }

    /// CMPPS・CMPSS・CMPPD・CMPSD: 欄ごとの比較の結果を全て 1 か 0 の欄にする。
    ///
    /// # 契約
    /// - 拒む: パックのメモリのオペランドが揃っていなければ #GP、読めなければ `Fault`、隠していない例外は #XM
    /// - 後: 比べた欄を述語 `which` が成り立てば全て 1、でなければ 0 にし、他の欄を一つ目のオペランドのままにした値を `dst` へ書いた
    /// - 変える: self
    /// - 失敗: 変えうる self.sse, self.bus — #XM でも MXCSR のフラグは立つ。Bus の実装は失敗の理由を控えてよい
    ///
    /// 篩型で絞らない: 述語の即値 `which` は下位 3 ビットだけを見るので全ての値を受け付ける
    #[flux_rs::spec(fn(&mut Self, u8, Lanes, RegBits, Xmm) -> Result<Done, Exit>)]
    pub(super) fn simd_compare(&mut self, which: u8, lanes: Lanes, dst: RegBits, src: Xmm) -> Result<Done, Exit> {
        let daz = self.old.sse.mode().daz;
        self.each_lane(lanes, dst, src, |a, b| {
            let (order, raised) = ieee::compare(lanes.size(), a, b, signaling(which), daz);
            (Ieee::exact(0, raised), if predicate(which, order) { u64::MAX } else { 0 })
        })
    }

    /// COMISS・UCOMISS・COMISD・UCOMISD: 比べた順を ZF・PF・CF にする (OF・SF・AF は 0)。
    ///
    /// # 契約
    /// - 拒む: メモリを読めなければ `Fault`、隠していない例外は #XM
    /// - 後: 順序が無ければ ZF・PF・CF、小さければ CF、等しければ ZF、大きければどれも立てない
    /// - 変える: self.sse, self.next, self.undefined, self.bus
    /// - 失敗: 変えうる self.sse, self.bus — #XM でも MXCSR のフラグは立つ。Bus の実装は失敗の理由を控えてよい
    pub(super) fn simd_compare_flags(&mut self, size: Size, quiet_nan_raises: bool, a: RegBits, b: Xmm) -> Result<Done, Exit> {
        let (bytes, bits) = width(size);
        let x = lane(self.old.sse.reg(a), bits, 0);
        let y = lane(self.xmm(b, bytes, false)?, bits, 0);
        let (order, raised) = ieee::compare(size, x, y, quiet_nan_raises, self.old.sse.mode().daz);
        self.settle(&[Ieee::exact(0, raised)])?;
        let value = match order {
            None => Flags::ZF | Flags::PF | Flags::CF,
            Some(core::cmp::Ordering::Less) => Flags::CF,
            Some(core::cmp::Ordering::Equal) => Flags::ZF,
            Some(core::cmp::Ordering::Greater) => 0,
        };
        self.flags(Update::new(Flags::STATUS, value, 0));
        Ok(Done::NOTHING)
    }

    /// 変換で XMM へ書く。
    ///
    /// # 契約
    /// - 拒む: パックのメモリのオペランドが揃っていなければ #GP、読めなければ `Fault`、隠していない例外は #XM
    /// - 後: 変換 `kind` の結果を `dst` へ書いた (CVTSS2SD・CVTSD2SS は上の欄を一つ目のオペランドのまま、パックの変換で欄が半分になるものは上を 0)
    /// - 変える: self.sse, self.bus
    /// - 失敗: 変えうる self.sse, self.bus — #XM でも MXCSR のフラグは立つ。Bus の実装は失敗の理由を控えてよい
    pub(super) fn convert(&mut self, kind: Convert, dst: RegBits, src: Xmm) -> Result<Done, Exit> {
        let b = self.xmm(src, convert_bytes(kind), convert_bytes(kind) == 16)?;
        let (value, results, count) = self.converted(kind, self.old.sse.reg(dst), b);
        self.settle_into(dst, value, first(&results, count))
    }

    /// 変換 `kind` を、一つ目のオペランド `old` と読んだ値 `b` に当てる (MMX の変換の命令も使う)。
    ///
    /// # 契約
    /// - 後: (書く値、欄ごとの結果、結果の欄の数)。CVTSS2SD・CVTSD2SS は上の欄を `old` のまま、他は書かない欄を 0 @test(sse_instructions_match_the_cpu) @test(mmx_instructions_match_the_cpu)
    ///
    /// 篩型で絞らない: 欄の値は生のビットの並びで、添字・長さには使わない
    #[flux_rs::spec(fn(&Self, Convert, u128, u128) -> (u128, [Ieee; 4], u32{v: v <= 4}))]
    pub(super) fn converted(&self, kind: Convert, old: u128, b: u128) -> (u128, [Ieee; 4], u32) {
        let mode = self.old.sse.mode();
        let to_int = |size: Size, bits: u64, truncate: bool| {
            let (value, raised) = ieee::to_int(size, bits, mode, truncate);
            Ieee::exact(u64::from(value), raised)
        };
        let from_int = |size: Size, bits: u64| ieee::from_int(size, i64::from(i32::from_ne_bytes(u32::try_from(bits & 0xFFFF_FFFF).unwrap_or(0).to_ne_bytes())), mode);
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

    /// CVTSI2SS・CVTSI2SD: 32 ビットの符号付き整数を下の欄へ変換する。
    ///
    /// # 契約
    /// - 拒む: メモリを読めなければ `Fault`、隠していない例外 (不正確) は #XM
    /// - 後: 下の欄を変換した値に、上の欄を `dst` のままにした
    /// - 変える: self.sse, self.bus
    /// - 失敗: 変えうる self.sse, self.bus — #XM でも MXCSR のフラグは立つ。Bus の実装は失敗の理由を控えてよい
    pub(super) fn convert_from_int(&mut self, size: Size, dst: RegBits, src: Place) -> Result<Done, Exit> {
        let value = self.read(Width::W32, src)?;
        self.simd().from_int(size, dst, value).map_err(super::simd_error)?;
        Ok(Done::NOTHING)
    }

    /// CVTSS2SI・CVTTSS2SI・CVTSD2SI・CVTTSD2SI: 下の欄を 32 ビットの符号付き整数へ変換する。
    ///
    /// # 契約
    /// - 拒む: メモリを読めなければ `Fault`、隠していない例外は #XM
    /// - 後: 汎用レジスタ `dst` を変換した値 (範囲の外と NaN は 0x80000000) にした
    /// - 変える: self.sse, self.next, self.bus
    /// - 失敗: 変えうる self.sse, self.bus — #XM でも MXCSR のフラグは立つ。Bus の実装は失敗の理由を控えてよい
    pub(super) fn convert_to_int(&mut self, size: Size, truncate: bool, dst: RegRef, src: Xmm) -> Result<Done, Exit> {
        let (bytes, bits) = width(size);
        let value = lane(self.xmm(src, bytes, false)?, bits, 0);
        let result = self.simd().to_int(size, truncate, value).map_err(super::simd_error)?;
        self.next.set_part(dst, result);
        Ok(Done::NOTHING)
    }

    /// PSLL・PSRL・PSRA: 欄ごとに即値か XMM の下位 64 ビットの数だけずらす。
    ///
    /// # 契約
    /// - 拒む: 数のメモリのオペランドが揃っていなければ #GP、読めなければ `Fault`
    /// - 後: 欄ごとにずらした値を `dst` へ書いた
    /// - 変える: self.sse, self.bus
    /// - 失敗: 変えうる self.bus — Bus の実装は失敗の理由を控えてよい
    pub(super) fn shift_lanes(&mut self, op: Shift, size: Lane, dst: RegBits, count: Count) -> Result<Done, Exit> {
        let count = match count {
            Count::Imm(imm) => u64::from(imm),
            Count::Xmm(src) => lane(self.xmm(src, 16, true)?, Lane::Q, 0),
        };
        let value = super::lanes::lanewise(size, self.old.sse.reg(dst), 0, |x, _| shift(op, size, x, count));
        Ok(self.write_xmm(dst, value))
    }
}
