//! SSE・SSE2 の浮動小数点の演算・比較・変換と、欄ごとのシフト。

use crate::alu::Update;
use crate::f80::Exceptions;
use crate::ieee::{self, Ieee, Mode, Size};
use crate::inst::sse::{Convert, Count, Float, Lane, Lanes, Shift, Vector, Xmm};
use crate::inst::Place;
use crate::state::{Flags, RegBits, RegRef, Width};

use super::lanes::{lane, shift, width, with_lane};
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
/// - 後: CVTPS2PD・CVTDQ2PD は 8、他は 16 @test(sse_instructions_match_the_cpu)
#[flux_rs::spec(fn(Convert) -> u8{v: v <= 16})]
pub(super) const fn convert_bytes(kind: Convert) -> u8 {
    match kind {
        Convert::Packed(Size::Single) | Convert::IntsToDoubles => 8,
        Convert::Packed(Size::Double) | Convert::DoublesToInts(_) | Convert::IntsToSingles | Convert::SinglesToInts(_) => 16,
    }
}

/// 変換 `kind` を MXCSR の制御 `mode` で、読んだ値 `b` に当てる (MMX の変換の命令も使う)。
///
/// # 契約
/// - 後: (書く値、欄ごとの結果、結果の欄の数)。書かない欄は 0 @test(sse_instructions_match_the_cpu) @test(mmx_instructions_match_the_cpu)
///
/// 篩型で絞らない: 欄の値は生のビットの並びで、添字・長さには使わない
#[flux_rs::spec(fn(Convert, Mode, u128) -> (u128, [Ieee; 4], u32{v: v <= 4}))]
pub(super) fn converted(kind: Convert, mode: Mode, b: u128) -> (u128, [Ieee; 4], u32) {
    let to_int = |size: Size, bits: u64, truncate: bool| {
        let (value, raised) = ieee::to_int(size, bits, mode, truncate);
        Ieee::exact(u64::from(value), raised)
    };
    let from_int = |size: Size, bits: u64| ieee::from_int(size, i64::from(i32::from_ne_bytes(u32::try_from(bits & 0xFFFF_FFFF).unwrap_or(0).to_ne_bytes())), mode);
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
            Convert::SinglesToInts(truncate) => to_int(Size::Single, x, truncate),
            Convert::DoublesToInts(truncate) => to_int(Size::Double, x, truncate),
        };
        value = with_lane(value, to_bits, index, result.bits);
    }
    (value, results, count)
}

impl<B: Bus> Ctx<'_, B> {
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

    /// COMISS・UCOMISS・COMISD・UCOMISD: 比べた順を ZF・PF・CF にする (OF・SF・AF は 0)。
    ///
    /// # 契約
    /// - 拒む: メモリを読めなければ `Fault`、隠していない例外は #XM
    /// - 後: 順序が無ければ ZF・PF・CF、小さければ CF、等しければ ZF、大きければどれも立てない
    /// - 変える: self.sse, self.next, self.undefined, self.bus
    /// - 失敗: 変えうる self.sse, self.bus — #XM でも MXCSR のフラグは立つ。Bus の実装は失敗の理由を控えてよい
    pub(super) fn simd_compare_flags(&mut self, size: Size, quiet_nan_raises: bool, a: RegBits, b: Xmm) -> Result<Done, Exit> {
        let (bytes, bits) = width(size);
        // 比べるのは SSA の評価と同じ Sse::compare_flags。
        let b = lane(self.xmm(b, bytes, false)?, bits, 0);
        let value = self.simd().compare_flags(size, quiet_nan_raises, a, b).map_err(super::simd_error)?;
        self.flags(Update::new(Flags::STATUS, value, 0));
        Ok(Done::NOTHING)
    }

    /// 128 ビットの演算 `op` を当てる (二つ目のオペランドはメモリから `bytes` バイト)。
    ///
    /// # 契約
    /// - 前: `bytes` は 16 以下 @flux
    /// - 拒む: 16 バイトのメモリのオペランドが揃っていなければ #GP、読めなければ `Fault`、隠していない例外は #XM
    /// - 後: `dst` を Sse::vector の結果にした
    /// - 変える: self.sse, self.bus
    /// - 失敗: 変えうる self.sse, self.bus — #XM でも MXCSR のフラグは立つ。Bus の実装は失敗の理由を控えてよい
    #[flux_rs::spec(fn(&mut Self, Vector, RegBits, Xmm, bytes: u8{bytes <= 16}) -> Result<Done, Exit>)]
    pub(super) fn vector(&mut self, op: Vector, dst: RegBits, src: Xmm, bytes: u8) -> Result<Done, Exit> {
        let b = self.xmm(src, bytes, bytes == 16)?;
        self.simd().vector(op, dst, b).map_err(super::simd_error)?;
        Ok(Done::NOTHING)
    }

    /// CVTSS2SD・CVTSD2SS: 大きさ `from` の下の欄を、もう一方の大きさの下の欄へ変換する。
    ///
    /// # 契約
    /// - 拒む: メモリを読めなければ `Fault`、隠していない例外は #XM
    /// - 後: 下の欄を変換した値に、上の欄を `dst` のままにした
    /// - 変える: self.sse, self.bus
    /// - 失敗: 変えうる self.sse, self.bus — #XM でも MXCSR のフラグは立つ。Bus の実装は失敗の理由を控えてよい
    pub(super) fn resize(&mut self, from: Size, dst: RegBits, src: Xmm) -> Result<Done, Exit> {
        let (bytes, bits) = width(from);
        let value = lane(self.xmm(src, bytes, false)?, bits, 0);
        self.simd().resize(from, dst, value).map_err(super::simd_error)?;
        Ok(Done::NOTHING)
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
        // ずらすのは SSA の評価と同じ Sse::shift。
        self.simd().shift(op, size, dst, count);
        Ok(Done::NOTHING)
    }
}

impl crate::sse::Sse {
    /// 128 ビットの演算 `op` を XMM `dst` と二つ目のオペランド `src` に当て、結果を XMM `dst` へ書く。
    ///
    /// # 契約
    /// - 拒む: 変換の隠していない例外があれば、その例外 (#XM。フラグは立てた後、XMM は変えない)
    /// - 後: XMM `dst` を演算の結果にし、変換なら起きた例外を MXCSR のフラグへ足した (整数の演算は MXCSR を変えない) @test(sse_instructions_match_the_cpu) @test(sake-ssa::ssa lift::sse_blocks_match_the_reference)
    /// - 変える: self.mxcsr, self.xmm
    /// - 失敗: 変えうる self.mxcsr — #XM でも起きた例外のフラグは立つ @test(sse_unmasked_exceptions_match_the_cpu)
    ///
    /// 篩型で絞らない: XMM の値は生のビットの並び
    #[flux_rs::spec(fn(&mut Self, Vector, dst: RegBits, u128) -> Result<(), Exceptions>)]
    pub fn vector(&mut self, op: Vector, dst: RegBits, src: u128) -> Result<(), Exceptions> {
        let old = self.reg(dst);
        let value = match op {
            Vector::Int(op, width) => super::lanes::lanewise(width, old, src, |x, y| super::lanes::int(op, width, x, y)),
            Vector::Mix(op) => super::lanes::mix(op, super::lanes::Span::Xmm, old, src),
            Vector::Convert(kind) => {
                let (value, results, count) = converted(kind, self.mode(), src);
                self.settle(first(&results, count))?;
                value
            }
        };
        self.set_xmm(dst, value);
        Ok(())
    }

    /// PSLL・PSRL・PSRA: XMM `dst` の幅 `width` の欄ごとに `count` だけずらす。
    ///
    /// # 契約
    /// - 後: XMM `dst` の欄ごとに、論理なら欄の幅以上で 0、算術なら符号で埋めて `count` だけずらした値にした @test(sse_instructions_match_the_cpu) @test(sake-ssa::ssa lift::sse_blocks_match_the_reference)
    /// - 変える: self.xmm
    ///
    /// 篩型で絞らない: ずらす量は全ての値を受け付ける (欄の幅以上も決めている)
    #[flux_rs::spec(fn(&mut Self, Shift, Lane, dst: RegBits, u64))]
    pub fn shift(&mut self, op: Shift, width: Lane, dst: RegBits, count: u64) {
        let value = super::lanes::lanewise(width, self.reg(dst), 0, |x, _| shift(op, width, x, count));
        self.set_xmm(dst, value);
    }
}
