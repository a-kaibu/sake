//! 制御と状態のレジスタ MXCSR。

use sake_isa::Fraction;
use crate::f80::{Exceptions, Rounding};
use crate::ieee::{self, Ieee, IntWidth, Mode, Size};
use super::{MXCSR_INIT, lane_mask};

/// [`MXCSR_INIT`] の下位 16 ビット (上位は 0)。
pub(super) const INIT_BITS: u16 = {
    let [low, high, upper, top] = MXCSR_INIT.to_le_bytes();
    assert!(upper == 0 && top == 0, "MXCSR の電源投入の値に予約のビットが立っている");
    u16::from_le_bytes([low, high])
};

/// DAZ。
pub(super) const DAZ: u16 = 1 << 6;

/// 例外の隠しの位置。
pub(super) const MASK_SHIFT: u16 = 7;

/// FTZ。
pub(super) const FTZ: u16 = 1 << 15;

/// 計算の前に決まる例外 (IE・DE・ZE)。
pub(super) const BEFORE: Exceptions = Exceptions::INVALID.with(Exceptions::DENORMAL).with(Exceptions::ZERO_DIVIDE);

/// 予約のビット (16 から 31) の立った MXCSR (LDMXCSR・FXRSTOR・NtContinue の CONTEXT では #GP)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ReservedMxcsr(pub u32);

/// MXCSR の値 (予約のビット 16 から 31 は型で持てない)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, sake_save::Save)]
pub struct Mxcsr(u16);

impl Mxcsr {
    /// 電源投入の後の値 ([`MXCSR_INIT`])。
    pub const INIT: Mxcsr = Mxcsr(INIT_BITS);

    /// # 契約
    /// - 後: 書けるビットが `bits` の値 @test(sake-cpu::ieee mxcsr_bits_decide_rounding_flush_and_daz)
    #[must_use]
    pub const fn from_bits(bits: u16) -> Mxcsr {
        Mxcsr(bits)
    }

    /// 32 ビットの値から (LDMXCSR・FXRSTOR)。
    ///
    /// # 契約
    /// - 拒む: 予約のビット (16 から 31) が立っていれば、その値の `ReservedMxcsr` (#GP) @test(sake-cpu::ieee mxcsr_bits_decide_rounding_flush_and_daz)
    /// - 後: 下の 16 ビットが `value` と同じ値 @test(sake-cpu::ieee mxcsr_bits_decide_rounding_flush_and_daz)
    #[flux_rs::spec(fn(value: u32[@v]) -> Result<Mxcsr, ReservedMxcsr>[#ok] ensures ok == (v < 65536))]
    pub const fn new(value: u32) -> Result<Mxcsr, ReservedMxcsr> {
        // ビット 16 以上が立つことは、値が 65536 以上であることと同じ (比較なら篩型の検査器が追える)。
        if value >= 65_536 {
            return Err(ReservedMxcsr(value));
        }
        Ok(Mxcsr(crate::u32_to_u16(value)))
    }

    /// 書けるビット (上位は常に 0)。
    ///
    /// # 契約
    /// - 後: 下位 16 ビット @test(sake-cpu::ieee mxcsr_bits_decide_rounding_flush_and_daz)
    #[must_use]
    pub const fn bits(self) -> u16 {
        self.0
    }

    /// 32 ビットの値 (STMXCSR が書く。予約のビットは 0)。
    ///
    /// # 契約
    /// - 後: 予約のビットが 0 の値 @test(sake-cpu::ieee mxcsr_bits_decide_rounding_flush_and_daz)
    #[must_use]
    pub fn get(self) -> u32 {
        u32::from(self.0)
    }

    /// 演算の丸め方 (方向・FTZ・DAZ)。FTZ は下位桁あふれを隠しているときだけ効く。
    ///
    /// # 契約
    /// - 後: MXCSR の RC の方向、FTZ が立ち下位桁あふれを隠していれば flush、DAZ が立っていれば daz @test(sse_instructions_match_the_cpu)
    #[must_use]
    pub const fn mode(self) -> Mode {
        let rounding = Rounding::from_control((self.0 >> 3) & 0xC00);
        let flush = self.0 & FTZ != 0 && self.masked().contains(Exceptions::UNDERFLOW);
        Mode { rounding, flush, daz: self.0 & DAZ != 0 }
    }

    /// 隠している例外。
    ///
    /// # 契約
    /// - 後: MXCSR のビット 7 から 12 の例外 @test(sse_instructions_match_the_cpu)
    #[must_use]
    pub const fn masked(self) -> Exceptions {
        Exceptions::from_bits((self.0 >> MASK_SHIFT) & 0x3F)
    }

    /// 例外のフラグを立てる (前からのフラグは残る)。
    ///
    /// # 契約
    /// - 後: MXCSR の例外のフラグに `raised` を加えたもの @test(sse_unmasked_exceptions_match_the_cpu)
    pub const fn raise_flags(&mut self, raised: Exceptions) {
        self.0 |= raised.bits();
    }

    /// 欄ごとの結果の例外を Intel SDM 11.5 の順で決め、MXCSR のフラグを立てる: どの欄かの計算の前の例外
    /// (IE・DE・ZE) を隠していなければ、計算の後の例外は調べずに #XM。そうでなければ計算の後の例外
    /// (OE・UE・PE) を足し、隠していないものがあれば #XM。
    ///
    /// # 契約
    /// - 拒む: 隠していない例外があれば、その例外 (#XM。フラグは立てた後)
    /// - 後: 起きた例外を MXCSR のフラグへ足した @test(sse_unmasked_exceptions_match_the_cpu)
    /// - 失敗: 変えうる self — #XM でも起きた例外のフラグは立つ @test(sse_unmasked_exceptions_match_the_cpu)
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

    /// 符号付きの整数 `value` を、大きさ `size` へ丸めたビット (CVTSI2SS・CVTSI2SD)。
    ///
    /// # 契約
    /// - 拒む: 隠していない例外 (不正確) があれば、その例外 (#XM。フラグは立てた後)
    /// - 後: 起きた例外をフラグへ足し、丸めた値のビット (大きさの上は 0) を返す @test(sse_instructions_match_the_cpu) @test(random_instructions_match_the_cpu)
    /// - 失敗: 変えうる self — #XM でも起きた例外のフラグは立つ @test(sse_unmasked_exceptions_match_the_cpu)
    #[flux_rs::spec(fn(&mut Self, Size, i64) -> Result<u64, Exceptions>)]
    pub fn from_int(&mut self, size: Size, value: i64) -> Result<u64, Exceptions> {
        let result = ieee::from_int(size, value, self.mode());
        self.settle(&[result])?;
        Ok(result.bits)
    }

    /// CVTSS2SI・CVTTSS2SI・CVTSD2SI・CVTTSD2SI: 欄 `bits` (大きさ `size`) を幅 `width` の符号付きの整数にする。
    ///
    /// # 契約
    /// - 拒む: 隠していない例外があれば、その例外 (#XM。フラグは立てた後)
    /// - 後: 起きた例外をフラグへ足し、変換した値 (範囲の外と NaN は符号のビットだけが 1。幅の上は 0) を返す @test(sse_instructions_match_the_cpu) @test(random_instructions_match_the_cpu)
    /// - 失敗: 変えうる self — #XM でも起きた例外のフラグは立つ @test(sse_unmasked_exceptions_match_the_cpu)
    #[flux_rs::spec(fn(&mut Self, Size, Fraction, u64, IntWidth) -> Result<u64, Exceptions>)]
    pub fn to_int(&mut self, size: Size, fraction: Fraction, bits: u64, width: IntWidth) -> Result<u64, Exceptions> {
        let (result, raised) = ieee::to_int(size, bits & lane_mask(size), self.mode(), fraction, width);
        self.settle(&[Ieee::exact(0, raised)])?;
        Ok(result)
    }
}
