//! SSE の状態: 8 つの 128 ビットの XMM レジスタと MXCSR (制御と状態のレジスタ)。
//!
//! MXCSR のビット: 0 から 5 は起きた例外のフラグ (IE DE ZE OE UE PE、x87 の状態語と同じ並び)、6 は DAZ、
//! 7 から 12 は例外の隠し (並びはフラグと同じ)、13・14 は丸めの方向 (x87 の RC と同じ番号)、15 は FTZ。
//! 16 から 31 は予約で、立てて書くと #GP。

use crate::f80::{Exceptions, Rounding};
use crate::ieee::{self, Ieee, Mode, Size};
use crate::inst::sse::Float;
use crate::state::{Flags, RegBits};

/// MXCSR の電源投入の値 (全ての例外を隠し、近い方へ丸める)。Windows のスレッドもこの値で始まる。
pub const MXCSR_INIT: u32 = 0x1F80;
/// MXCSR の書けるビット (FXSAVE が書く MXCSR_MASK。DAZ を持つ)。書けるビットは下位 16 ビットちょうどなので、
/// [`Sse`] は MXCSR を u16 で持ち、予約のビットを立てた値は型で持てない。
pub const MXCSR_MASK: u32 = 0xFFFF;
const _: () = assert!(MXCSR_MASK == 0xFFFF, "MXCSR の書けるビットが u16 に収まらない (Sse の欄の型を見直す)");
/// [`MXCSR_INIT`] の下位 16 ビット (上位は 0)。
const INIT_BITS: u16 = {
    let [low, high, upper, top] = MXCSR_INIT.to_le_bytes();
    assert!(upper == 0 && top == 0, "MXCSR の電源投入の値に予約のビットが立っている");
    u16::from_le_bytes([low, high])
};
/// DAZ。
const DAZ: u16 = 1 << 6;
/// 例外の隠しの位置。
const MASK_SHIFT: u16 = 7;
/// FTZ。
const FTZ: u16 = 1 << 15;

/// 計算の前に決まる例外 (IE・DE・ZE)。
const BEFORE: Exceptions = Exceptions::INVALID.with(Exceptions::DENORMAL).with(Exceptions::ZERO_DIVIDE);

/// 欄の大きさ `size` の欄のビット。
///
/// # 契約
/// - 後: 単精度は下位 32 ビット、倍精度は下位 64 ビットが全て 1 @flux
#[flux_rs::spec(fn(Size[@s]) -> u64[if s == Size::Single { 4294967295 } else { 18446744073709551615 }])]
const fn lane_mask(size: Size) -> u64 {
    match size {
        Size::Single => 0xFFFF_FFFF,
        Size::Double => u64::MAX,
    }
}

/// 浮動小数点の演算 `op` を一つの欄 (`a` は一つ目、`b` は二つ目のオペランド) に当てた、例外を隠したときの結果。
///
/// # 契約
/// - 前: RCP・RSQRT は単精度 @caller
/// - 後: 演算 `op` の結果のビットと起きた例外 (SQRT・RCP・RSQRT は `b` だけを使う) @test(sse_instructions_match_the_cpu)
///
/// 篩型で絞らない: 欄のビット `a`・`b` は生の並びで、どの 64 ビットも意味を持つ。結果のビットもビット演算で作るので篩型には載らない
#[must_use]
#[flux_rs::spec(fn(Float, Size, u64, u64, Mode) -> Ieee)]
pub fn float(op: Float, size: Size, a: u64, b: u64, mode: Mode) -> Ieee {
    let single = || u32::try_from(b & 0xFFFF_FFFF).unwrap_or(0);
    match op {
        Float::Add => ieee::add(size, a, b, false, mode),
        Float::Sub => ieee::add(size, a, b, true, mode),
        Float::Mul => ieee::mul(size, a, b, mode),
        Float::Div => ieee::div(size, a, b, mode),
        Float::Min => ieee::min_max(size, a, b, false, mode.daz),
        Float::Max => ieee::min_max(size, a, b, true, mode.daz),
        Float::Sqrt => ieee::sqrt(size, b, mode),
        Float::Rcp => Ieee::exact(u64::from(ieee::reciprocal(single())), Exceptions::NONE),
        Float::Rsqrt => Ieee::exact(u64::from(ieee::reciprocal_root(single())), Exceptions::NONE),
        Float::Compare(predicate) => {
            let (order, raised) = ieee::compare(size, a, b, predicate.signaling(), mode.daz);
            Ieee::exact(if predicate.holds(order) { lane_mask(size) } else { 0 }, raised)
        }
    }
}

/// 予約のビット (16 から 31) の立った MXCSR (LDMXCSR・FXRSTOR・NtContinue の CONTEXT では #GP)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ReservedMxcsr(pub u32);

/// SSE の状態。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sse {
    /// XMM0 から XMM7 (小さい順のバイトの 128 ビットの値)。
    pub xmm: [u128; 8],
    /// MXCSR (予約のビット 16 から 31 は型で持てない)。
    mxcsr: u16,
}

impl Sse {
    /// 電源投入の後の状態 (XMM は 0、MXCSR は [`MXCSR_INIT`])。
    pub const INIT: Sse = Sse { xmm: [0; 8], mxcsr: INIT_BITS };

    /// MXCSR。
    ///
    /// # 契約
    /// - 後: MXCSR (予約のビットは 0) @test(sse_instructions_match_the_cpu)
    ///
    /// 篩型で絞らない: 予約のビットは常に 0 (65536 未満) だが、その維持はビットごとの OR に依存し、ビット演算の値は篩型に載らない
    #[must_use]
    #[flux_rs::spec(fn(&Self) -> u32)]
    pub fn mxcsr(&self) -> u32 {
        u32::from(self.mxcsr)
    }

    /// MXCSR の書けるビット (予約のビットを持たない値)。
    ///
    /// # 契約
    /// - 後: MXCSR の下位 16 ビット (上位は常に 0) @test(mxcsr_bits_decide_rounding_flush_and_daz)
    ///
    /// 篩型で絞らない: MXCSR の書けるビットは u16 の全ての値をとる
    #[flux_rs::sig(fn(&Sse) -> u16)]
    #[must_use]
    pub const fn mxcsr_bits(&self) -> u16 {
        self.mxcsr
    }

    /// MXCSR を書ける値で書く (予約のビットは型で持てないので失敗しない)。
    ///
    /// # 契約
    /// - 後: MXCSR が `bits` @test(mxcsr_bits_decide_rounding_flush_and_daz)
    /// - 変える: self.mxcsr
    ///
    /// 篩型で絞らない: MXCSR の書けるビットは u16 の全ての値をとる
    #[flux_rs::sig(fn(&mut Sse, u16))]
    pub const fn set_mxcsr_bits(&mut self, bits: u16) {
        self.mxcsr = bits;
    }

    /// MXCSR を書く (LDMXCSR・FXRSTOR)。
    ///
    /// # 契約
    /// - 拒む: 予約のビット (16 から 31) が立っていれば、その値の `ReservedMxcsr` (#GP。状態は変えない)
    /// - 後: MXCSR が `value` @test(sse_instructions_match_the_cpu)
    /// - 変える: self.mxcsr
    /// - 失敗: 何も変えない @test(a_saved_context_restores_the_same_fpu)
    #[flux_rs::spec(fn(&mut Self, value: u32[@v]) -> Result<(), ReservedMxcsr>[#ok]
        ensures ok == (v < 65536))]
    pub const fn set_mxcsr(&mut self, value: u32) -> Result<(), ReservedMxcsr> {
        // ビット 16 以上が立つことは、値が 65536 以上であることと同じ (比較なら篩型の検査器が追える)。
        if value >= 65_536 {
            return Err(ReservedMxcsr(value));
        }
        self.mxcsr = crate::u32_to_u16(value);
        Ok(())
    }

    /// XMM レジスタ `index`。
    ///
    /// # 契約
    /// - 前: `index` は 0 から 7 @flux
    /// - 後: XMM(`index`) の値 @test(sse_instructions_match_the_cpu)
    #[must_use]
    #[flux_rs::spec(fn(&Self, index: RegBits) -> u128)]
    pub fn reg(&self, index: RegBits) -> u128 {
        self.xmm.get(crate::u8_to_usize(index)).copied().unwrap_or(0)
    }

    /// XMM レジスタ `index` へ書く。
    ///
    /// # 契約
    /// - 前: `index` は 0 から 7 @flux
    /// - 後: XMM(`index`) が `value` @test(sse_instructions_match_the_cpu)
    /// - 変える: self.xmm
    #[flux_rs::spec(fn(&mut Self, index: RegBits, value: u128))]
    pub fn set_xmm(&mut self, index: RegBits, value: u128) {
        if let Some(slot) = self.xmm.get_mut(crate::u8_to_usize(index)) {
            *slot = value;
        }
    }

    /// 演算の丸め方 (方向・FTZ・DAZ)。FTZ は下位桁あふれを隠しているときだけ効く。
    ///
    /// # 契約
    /// - 後: MXCSR の RC の方向、FTZ が立ち下位桁あふれを隠していれば flush、DAZ が立っていれば daz @test(sse_instructions_match_the_cpu)
    #[must_use]
    pub const fn mode(&self) -> Mode {
        let rounding = Rounding::from_control((self.mxcsr >> 3) & 0xC00);
        let flush = self.mxcsr & FTZ != 0 && self.masked().contains(Exceptions::UNDERFLOW);
        Mode { rounding, flush, daz: self.mxcsr & DAZ != 0 }
    }

    /// 隠している例外。
    ///
    /// # 契約
    /// - 後: MXCSR のビット 7 から 12 の例外 @test(sse_instructions_match_the_cpu)
    #[must_use]
    pub const fn masked(&self) -> Exceptions {
        Exceptions::from_bits((self.mxcsr >> MASK_SHIFT) & 0x3F)
    }

    /// 例外のフラグを立てる (前からのフラグは残る)。
    ///
    /// # 契約
    /// - 後: MXCSR の例外のフラグに `raised` を加えたもの @test(sse_unmasked_exceptions_match_the_cpu)
    /// - 変える: self.mxcsr
    pub const fn raise_flags(&mut self, raised: Exceptions) {
        self.mxcsr |= raised.bits();
    }

    /// 欄ごとの結果の例外を Intel SDM 11.5 の順で決め、MXCSR のフラグを立てる: どの欄かの計算の前の例外
    /// (IE・DE・ZE) を隠していなければ、計算の後の例外は調べずに #XM。そうでなければ計算の後の例外
    /// (OE・UE・PE) を足し、隠していないものがあれば #XM。
    ///
    /// # 契約
    /// - 拒む: 隠していない例外があれば、その例外 (#XM。フラグは立てた後)
    /// - 後: 起きた例外を MXCSR のフラグへ足した @test(sse_unmasked_exceptions_match_the_cpu)
    /// - 変える: self.mxcsr
    /// - 失敗: 変えうる self.mxcsr — #XM でも起きた例外のフラグは立つ @test(sse_unmasked_exceptions_match_the_cpu)
    ///
    /// 篩型で絞らない: 欄の結果の列はどの長さも同じ規則で畳む
    #[flux_rs::spec(fn(&mut Self, &[Ieee]) -> Result<(), Exceptions>)]
    pub fn settle(&mut self, results: &[Ieee]) -> Result<(), Exceptions> {
        let masked = self.masked();
        let unmasked = |raised: Exceptions| Exceptions::from_bits(raised.bits() & !masked.bits());
        let before = results.iter().fold(Exceptions::NONE, |all, result| all.with(Exceptions::from_bits(result.raised.bits() & BEFORE.bits())));
        if unmasked(before) != Exceptions::NONE {
            self.raise_flags(before);
            return Err(unmasked(before));
        }
        let mut after = Exceptions::NONE;
        for result in results {
            let mut raised = Exceptions::from_bits(result.raised.bits() & !BEFORE.bits());
            let underflow = result.tiny && !masked.contains(Exceptions::UNDERFLOW);
            let overflow = raised.contains(Exceptions::OVERFLOW) && !masked.contains(Exceptions::OVERFLOW);
            if underflow || overflow {
                // 隠していない上位・下位桁あふれ: 小さすぎれば正確でも UE、PE は指数の範囲を限らずに丸めたときの不正確。
                raised = Exceptions::from_bits(raised.bits() & !Exceptions::PRECISION.bits() & !Exceptions::UNDERFLOW.bits());
                if underflow {
                    raised = raised.with(Exceptions::UNDERFLOW);
                }
                if result.rounded {
                    raised = raised.with(Exceptions::PRECISION);
                }
            }
            after = after.with(raised);
        }
        self.raise_flags(before.with(after));
        if unmasked(after) != Exceptions::NONE {
            return Err(unmasked(after));
        }
        Ok(())
    }

    /// 結果 `result` の例外を決めてから、XMM `dst` の最下位の欄 (大きさ `size`) を結果にする (上の欄はそのまま)。
    ///
    /// # 契約
    /// - 拒む: 隠していない例外があれば、その例外 (#XM。フラグは立てた後、XMM は変えない)
    /// - 後: 起きた例外を MXCSR のフラグへ足し、XMM `dst` の最下位の欄を `result` のビットにした @test(sse_instructions_match_the_cpu)
    /// - 変える: self.mxcsr, self.xmm
    /// - 失敗: 変えうる self.mxcsr — #XM でも起きた例外のフラグは立つ @test(sse_unmasked_exceptions_match_the_cpu)
    #[flux_rs::spec(fn(&mut Self, Size, dst: RegBits, Ieee) -> Result<(), Exceptions>)]
    fn settle_low(&mut self, size: Size, dst: RegBits, result: Ieee) -> Result<(), Exceptions> {
        self.settle(&[result])?;
        let mask = u128::from(lane_mask(size));
        let value = (self.reg(dst) & !mask) | (u128::from(result.bits) & mask);
        self.set_xmm(dst, value);
        Ok(())
    }

    /// XMM `reg` の最下位の欄のビット。
    ///
    /// # 契約
    /// - 後: 単精度なら下位 32 ビット、倍精度なら下位 64 ビット
    ///
    /// 篩型で絞らない: 欄は生のビットの並び
    #[flux_rs::spec(fn(&Self, Size, reg: RegBits) -> u64)]
    fn low(&self, size: Size, reg: RegBits) -> u64 {
        u64::try_from(self.reg(reg) & u128::from(lane_mask(size))).unwrap_or(0)
    }

    /// スカラーの演算 (ADDSS・SUBSD・SQRTSD など): XMM `dst` の最下位の欄を、その欄と二つ目のオペランドの
    /// 最下位の欄 `src` (単精度は下位 32 ビットだけを使う) に演算 `op` を当てた値にする。
    ///
    /// # 契約
    /// - 前: RCP・RSQRT は単精度 @caller
    /// - 拒む: 隠していない例外があれば、その例外 (#XM。フラグは立てた後、XMM は変えない)
    /// - 後: 起きた例外を MXCSR のフラグへ足し、XMM `dst` の最下位の欄を結果にした (上の欄はそのまま) @test(sse_instructions_match_the_cpu)
    /// - 変える: self.mxcsr, self.xmm
    /// - 失敗: 変えうる self.mxcsr — #XM でも起きた例外のフラグは立つ @test(sse_unmasked_exceptions_match_the_cpu)
    #[flux_rs::spec(fn(&mut Self, Float, Size, dst: RegBits, u64) -> Result<(), Exceptions>)]
    pub fn scalar(&mut self, op: Float, size: Size, dst: RegBits, src: u64) -> Result<(), Exceptions> {
        let mask = lane_mask(size);
        let result = float(op, size, self.low(size, dst), src & mask, self.mode());
        self.settle_low(size, dst, result)
    }

    /// パックの演算 (ADDPS・MULPD・SQRTPS・MINPD など): XMM `dst` の全ての欄 (単精度は 32 ビットの四つ、倍精度は
    /// 64 ビットの二つ) を、その欄と二つ目のオペランド `src` の同じ欄に演算 `op` を当てた値にする。例外は全ての欄の
    /// 結果から [`Sse::settle`] が一度に決める。
    ///
    /// # 契約
    /// - 前: RCP・RSQRT は単精度 @caller
    /// - 拒む: 隠していない例外があれば、その例外 (#XM。フラグは立てた後、XMM は変えない)
    /// - 後: 起きた例外を MXCSR のフラグへ足し、XMM `dst` の欄ごとに結果にした @test(sse_instructions_match_the_cpu)
    /// - 変える: self.mxcsr, self.xmm
    /// - 失敗: 変えうる self.mxcsr — #XM でも起きた例外のフラグは立つ @test(sse_unmasked_exceptions_match_the_cpu)
    #[flux_rs::spec(fn(&mut Self, Float, Size, dst: RegBits, u128) -> Result<(), Exceptions>)]
    pub fn packed(&mut self, op: Float, size: Size, dst: RegBits, src: u128) -> Result<(), Exceptions> {
        let mask = lane_mask(size);
        let (count, bits) = match size {
            Size::Single => (4u32, 32u32),
            Size::Double => (2, 64),
        };
        let a = self.reg(dst);
        let mode = self.mode();
        let mut results = [Ieee::exact(0, Exceptions::NONE); 4];
        let mut value = 0u128;
        for (index, result) in (0..count).zip(results.iter_mut()) {
            let shift = bits.saturating_mul(index);
            let lane = |x: u128| u64::try_from(x.checked_shr(shift).unwrap_or(0) & u128::from(mask)).unwrap_or(0);
            *result = float(op, size, lane(a), lane(src), mode);
            value |= u128::from(result.bits & mask).checked_shl(shift).unwrap_or(0);
        }
        self.settle(results.get(..usize::try_from(count).unwrap_or(0)).unwrap_or(&[]))?;
        self.set_xmm(dst, value);
        Ok(())
    }

    /// COMISS・COMISD (`signaling`)・UCOMISS・UCOMISD: XMM `a` の最下位の欄と、二つ目のオペランドの最下位の欄 `b` を比べた
    /// STATUS のフラグ (OF・SF・AF は 0)。
    ///
    /// # 契約
    /// - 拒む: 隠していない例外があれば、その例外 (#XM。フラグは立てた後)
    /// - 後: 起きた例外を MXCSR のフラグへ足し、順序が無ければ ZF・PF・CF、小さければ CF、等しければ ZF、大きければ 0 を返す @test(sse_instructions_match_the_cpu)
    /// - 変える: self.mxcsr
    /// - 失敗: 変えうる self.mxcsr — #XM でも起きた例外のフラグは立つ @test(sse_unmasked_exceptions_match_the_cpu)
    ///
    /// 篩型で絞らない: `b` は生のビットの並びで、結果はフラグのビットの並び
    #[flux_rs::spec(fn(&mut Self, Size, bool, a: RegBits, u64) -> Result<u32, Exceptions>)]
    pub fn compare_flags(&mut self, size: Size, signaling: bool, a: RegBits, b: u64) -> Result<u32, Exceptions> {
        let (order, raised) = ieee::compare(size, self.low(size, a), b & lane_mask(size), signaling, self.mode().daz);
        self.settle(&[Ieee::exact(0, raised)])?;
        Ok(match order {
            None => Flags::ZF | Flags::PF | Flags::CF,
            Some(core::cmp::Ordering::Less) => Flags::CF,
            Some(core::cmp::Ordering::Equal) => Flags::ZF,
            Some(core::cmp::Ordering::Greater) => 0,
        })
    }

    /// CVTSI2SS・CVTSI2SD: XMM `dst` の最下位の欄を、符号付きの 32 ビットの整数 `value` を丸めた値にする。
    ///
    /// # 契約
    /// - 拒む: 隠していない例外 (不正確) があれば、その例外 (#XM。フラグは立てた後、XMM は変えない)
    /// - 後: 起きた例外を MXCSR のフラグへ足し、XMM `dst` の最下位の欄を変換した値にした (上の欄はそのまま) @test(sse_instructions_match_the_cpu)
    /// - 変える: self.mxcsr, self.xmm
    /// - 失敗: 変えうる self.mxcsr — #XM でも起きた例外のフラグは立つ @test(sse_unmasked_exceptions_match_the_cpu)
    #[flux_rs::spec(fn(&mut Self, Size, dst: RegBits, u32) -> Result<(), Exceptions>)]
    pub fn from_int(&mut self, size: Size, dst: RegBits, value: u32) -> Result<(), Exceptions> {
        let result = ieee::from_int(size, i64::from(i32::from_ne_bytes(value.to_ne_bytes())), self.mode());
        self.settle_low(size, dst, result)
    }

    /// CVTSS2SD・CVTSD2SS: XMM `dst` の最下位の欄を、大きさ `from` の欄 `src` をもう一方の大きさに丸めた値にする。
    ///
    /// # 契約
    /// - 拒む: 隠していない例外があれば、その例外 (#XM。フラグは立てた後、XMM は変えない)
    /// - 後: 起きた例外を MXCSR のフラグへ足し、XMM `dst` の最下位の欄を変換した値にした (上の欄はそのまま) @test(sse_instructions_match_the_cpu)
    /// - 変える: self.mxcsr, self.xmm
    /// - 失敗: 変えうる self.mxcsr — #XM でも起きた例外のフラグは立つ @test(sse_unmasked_exceptions_match_the_cpu)
    #[flux_rs::spec(fn(&mut Self, Size, dst: RegBits, u64) -> Result<(), Exceptions>)]
    pub fn resize(&mut self, from: Size, dst: RegBits, src: u64) -> Result<(), Exceptions> {
        let to = from.other();
        let result = ieee::convert(from, to, src & lane_mask(from), self.mode());
        self.settle_low(to, dst, result)
    }

    /// CVTDQ2PD: XMM `dst` の二つの倍精度の欄を、符号付きの 32 ビットの整数 `values` (下位から) の値にする。32 ビットの整数は
    /// 倍精度で常に正確なので、例外は起きず MXCSR は変わらない。
    ///
    /// # 契約
    /// - 後: XMM `dst` の欄 i を `values[i]` と等しい倍精度の値にした @test(sake-ssa::ssa lift::sse_blocks_match_the_reference)
    /// - 変える: self.xmm
    #[flux_rs::spec(fn(&mut Self, dst: RegBits, [u32; 2]))]
    pub fn from_ints(&mut self, dst: RegBits, values: [u32; 2]) {
        let [low, high] = values.map(|value| u128::from(f64::from(i32::from_ne_bytes(value.to_ne_bytes())).to_bits()));
        self.set_xmm(dst, low | (high << 64));
    }

    /// CVTSS2SI・CVTTSS2SI・CVTSD2SI・CVTTSD2SI: 欄 `bits` (大きさ `size`) を符号付きの 32 ビットの整数にする。
    ///
    /// # 契約
    /// - 拒む: 隠していない例外があれば、その例外 (#XM。フラグは立てた後)
    /// - 後: 起きた例外を MXCSR のフラグへ足し、変換した値 (範囲の外と NaN は 0x80000000) を返す @test(sse_instructions_match_the_cpu)
    /// - 変える: self.mxcsr
    /// - 失敗: 変えうる self.mxcsr — #XM でも起きた例外のフラグは立つ @test(sse_unmasked_exceptions_match_the_cpu)
    ///
    /// 篩型で絞らない: `bits` は生の並びで、結果の整数も範囲の外は 0x80000000 と全幅を使う
    #[flux_rs::spec(fn(&mut Self, Size, bool, u64) -> Result<u32, Exceptions>)]
    pub fn to_int(&mut self, size: Size, truncate: bool, bits: u64) -> Result<u32, Exceptions> {
        let (result, raised) = ieee::to_int(size, bits & lane_mask(size), self.mode(), truncate);
        self.settle(&[Ieee::exact(0, raised)])?;
        Ok(result)
    }
}

#[cfg(test)]
mod tests {
    use super::Sse;

    /// XMM の番号ごとに書いた値を、その番号でだけ読める (他の番号は変わらない)。
    #[test]
    fn each_xmm_register_holds_its_own_value() {
        let mut sse = Sse::INIT;
        for i in 0u8..8 {
            sse.set_xmm(i % 8, u128::from(i) << 100 | 0x1234_5678);
        }
        for i in 0u8..8 {
            assert_eq!(sse.reg(i % 8), u128::from(i) << 100 | 0x1234_5678, "XMM{i}");
            assert_eq!(sse.xmm[usize::from(i)], u128::from(i) << 100 | 0x1234_5678);
        }
    }
}
