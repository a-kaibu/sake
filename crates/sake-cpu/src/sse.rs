//! SSE の状態: 8 つの 128 ビットの XMM レジスタと MXCSR (制御と状態のレジスタ)。
//!
//! MXCSR のビット: 0 から 5 は起きた例外のフラグ (IE DE ZE OE UE PE、x87 の状態語と同じ並び)、6 は DAZ、
//! 7 から 12 は例外の隠し (並びはフラグと同じ)、13・14 は丸めの方向 (x87 の RC と同じ番号)、15 は FTZ。
//! 16 から 31 は予約で、立てて書くと #GP。

use crate::f80::{Exceptions, Rounding};
use crate::ieee::Mode;

/// MXCSR の電源投入の値 (全ての例外を隠し、近い方へ丸める)。Windows のスレッドもこの値で始まる。
pub const MXCSR_INIT: u32 = 0x1F80;
/// MXCSR の書けるビット (FXSAVE が書く MXCSR_MASK。DAZ を持つ)。
pub const MXCSR_MASK: u32 = 0xFFFF;
/// DAZ。
const DAZ: u32 = 1 << 6;
/// 例外の隠しの位置。
const MASK_SHIFT: u32 = 7;
/// FTZ。
const FTZ: u32 = 1 << 15;

/// 予約のビット (16 から 31) の立った MXCSR (LDMXCSR・FXRSTOR・NtContinue の CONTEXT では #GP)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ReservedMxcsr(pub u32);

/// SSE の状態。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sse {
    /// XMM0 から XMM7 (小さい順のバイトの 128 ビットの値)。
    pub xmm: [u128; 8],
    /// MXCSR (予約のビットは常に 0)。
    mxcsr: u32,
}

impl Sse {
    /// 電源投入の後の状態 (XMM は 0、MXCSR は [`MXCSR_INIT`])。
    pub const INIT: Sse = Sse { xmm: [0; 8], mxcsr: MXCSR_INIT };

    /// MXCSR。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: MXCSR (予約のビットは 0) @test(sse_instructions_match_the_cpu)
    #[must_use]
    pub const fn mxcsr(&self) -> u32 {
        self.mxcsr
    }

    /// MXCSR を書く (LDMXCSR・FXRSTOR)。
    ///
    /// # 契約
    /// - 前: なし
    /// - 拒む: 予約のビット (16 から 31) が立っていれば、その値の `ReservedMxcsr` (#GP。状態は変えない)
    /// - 後: MXCSR が `value` @test(sse_instructions_match_the_cpu)
    /// - 変える: self.mxcsr
    /// - 失敗: 何も変えない @test(a_saved_context_restores_the_same_fpu)
    pub fn set_mxcsr(&mut self, value: u32) -> Result<(), ReservedMxcsr> {
        if value & !MXCSR_MASK != 0 {
            return Err(ReservedMxcsr(value));
        }
        self.mxcsr = value;
        Ok(())
    }

    /// XMM レジスタ `index` (下位 3 ビット)。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: XMM(`index & 7`) の値 @test(sse_instructions_match_the_cpu)
    #[must_use]
    pub fn reg(&self, index: u8) -> u128 {
        self.xmm.get(usize::from(index & 7)).copied().unwrap_or(0)
    }

    /// XMM レジスタ `index` (下位 3 ビット) へ書く。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: XMM(`index & 7`) が `value` @test(sse_instructions_match_the_cpu)
    /// - 変える: self.xmm
    pub fn set_xmm(&mut self, index: u8, value: u128) {
        if let Some(slot) = self.xmm.get_mut(usize::from(index & 7)) {
            *slot = value;
        }
    }

    /// 演算の丸め方 (方向・FTZ・DAZ)。FTZ は下位桁あふれを隠しているときだけ効く。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: MXCSR の RC の方向、FTZ が立ち下位桁あふれを隠していれば flush、DAZ が立っていれば daz @test(sse_instructions_match_the_cpu)
    #[must_use]
    pub fn mode(&self) -> Mode {
        let rounding = Rounding::from_control(u16::try_from((self.mxcsr >> 3) & 0xC00).unwrap_or(0));
        let flush = self.mxcsr & FTZ != 0 && self.masked().contains(Exceptions::UNDERFLOW);
        Mode { rounding, flush, daz: self.mxcsr & DAZ != 0 }
    }

    /// 隠している例外。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: MXCSR のビット 7 から 12 の例外 @test(sse_instructions_match_the_cpu)
    #[must_use]
    pub fn masked(&self) -> Exceptions {
        Exceptions::from_bits(u16::try_from((self.mxcsr >> MASK_SHIFT) & 0x3F).unwrap_or(0))
    }

    /// 例外のフラグを立てる (前からのフラグは残る)。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: MXCSR の例外のフラグに `raised` を加えたもの @test(sse_unmasked_exceptions_match_the_cpu)
    /// - 変える: self.mxcsr
    pub fn raise_flags(&mut self, raised: Exceptions) {
        self.mxcsr |= u32::from(raised.bits());
    }
}
