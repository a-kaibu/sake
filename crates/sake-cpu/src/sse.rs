//! SSE の状態: 8 つの 128 ビットの XMM レジスタと MXCSR (制御と状態のレジスタ)。
//!
//! MXCSR のビット: 0 から 5 は起きた例外のフラグ (IE DE ZE OE UE PE、x87 の状態語と同じ並び)、6 は DAZ、
//! 7 から 12 は例外の隠し (並びはフラグと同じ)、13・14 は丸めの方向 (x87 の RC と同じ番号)、15 は FTZ。
//! 16 から 31 は予約で、立てて書くと #GP。

use sake_isa::{Operands, Fraction};
use sake_num::{Absent, OrAbsent as _};

use crate::alu::Update;
use crate::f80::Exceptions;
use crate::ieee::{self, Ieee, IntWidth, Mode, Size};
use crate::inst::sse::{Binary, Convert, Float};
use crate::state::RegBits;

pub mod lanes;
pub mod extended;
pub mod strings;
mod aes;
mod sse3;
mod wide;
pub(crate) mod ssse3;
mod rounding;
pub(crate) mod binary;

/// MXCSR の電源投入の値 (全ての例外を隠し、近い方へ丸める)。Windows のスレッドもこの値で始まる。
pub const MXCSR_INIT: u32 = 0x1F80;
/// MXCSR の書けるビット (FXSAVE が書く MXCSR_MASK。DAZ を持つ)。書けるビットは下位 16 ビットちょうどなので、
/// [`Mxcsr`] は u16 で持ち、予約のビットを立てた値は型で持てない。
pub const MXCSR_MASK: u32 = 0xFFFF;
const _: () = assert!(MXCSR_MASK == 0xFFFF, "MXCSR の書けるビットが u16 に収まらない (Mxcsr の欄の型を見直す)");
/// 欄の大きさ `size` の欄のビット。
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
#[must_use]
pub fn float(op: Float, size: Size, Operands { a, b }: Operands<u64>, mode: Mode) -> Ieee {
    let single = || crate::alu::low32(b);
    match op {
        Float::Add => ieee::add(size, Operands { a, b }, false, mode),
        Float::Sub => ieee::add(size, Operands { a, b }, true, mode),
        Float::Mul => ieee::mul(size, Operands { a, b }, mode),
        Float::Div => ieee::div(size, Operands { a, b }, mode),
        Float::Min => ieee::min_max(size, Operands { a, b }, false, mode),
        Float::Max => ieee::min_max(size, Operands { a, b }, true, mode),
        Float::Sqrt => ieee::sqrt(size, b, mode),
        Float::Rcp => Ieee::exact(u64::from(ieee::reciprocal(single())), Exceptions::NONE),
        Float::Rsqrt => Ieee::exact(u64::from(ieee::reciprocal_root(single())), Exceptions::NONE),
        Float::Compare(predicate) => {
            let (order, raised) = ieee::compare(size, Operands { a, b }, predicate.signaling(), mode);
            Ieee::exact(if predicate.holds(order) { lane_mask(size) } else { 0 }, raised)
        }
    }
}

/// SSE の状態。
#[derive(Clone, Copy, Debug, PartialEq, Eq, sake_save::Save)]
pub struct Sse {
    /// XMM0 から XMM7 (小さい順のバイトの 128 ビットの値)。
    pub xmm: [u128; 8],
    /// MXCSR。
    pub(crate) mxcsr: Mxcsr,
}

impl Sse {
    /// 電源投入の後の状態 (XMM は 0、MXCSR は [`MXCSR_INIT`])。
    pub const INIT: Sse = Sse { xmm: [0; 8], mxcsr: Mxcsr::INIT };

    /// MXCSR。
    ///
    /// # 契約
    /// - 後: MXCSR (予約のビットは 0) @test(sse_instructions_match_the_cpu)
    #[must_use]
    pub fn mxcsr(&self) -> u32 {
        self.mxcsr.get()
    }

    /// MXCSR の書けるビット (予約のビットを持たない値)。
    ///
    /// # 契約
    /// - 後: MXCSR の下位 16 ビット (上位は常に 0) @test(mxcsr_bits_decide_rounding_flush_and_daz)
    #[must_use]
    pub const fn mxcsr_bits(&self) -> u16 {
        self.mxcsr.bits()
    }

    /// MXCSR を書ける値で書く (予約のビットは型で持てないので失敗しない)。
    ///
    /// # 契約
    /// - 後: MXCSR が `bits` @test(mxcsr_bits_decide_rounding_flush_and_daz)
    #[flux_rs::sig(fn(&mut Sse, u16))]
    pub const fn set_mxcsr_bits(&mut self, bits: u16) {
        self.mxcsr = Mxcsr::from_bits(bits);
    }

    /// MXCSR を書く (LDMXCSR・FXRSTOR)。
    ///
    /// # 契約
    /// - 拒む: 予約のビット (16 から 31) が立っていれば、その値の `ReservedMxcsr` (#GP。状態は変えない)
    /// - 後: MXCSR が `value` @test(sse_instructions_match_the_cpu)
    /// - 失敗: 何も変えない @test(a_saved_context_restores_the_same_fpu)
    #[flux_rs::spec(fn(&mut Self, value: u32[@v]) -> Result<(), ReservedMxcsr>[#ok]
        ensures ok == (v < 65536))]
    pub const fn set_mxcsr(&mut self, value: u32) -> Result<(), ReservedMxcsr> {
        match Mxcsr::new(value) {
            Ok(mxcsr) => {
                self.mxcsr = mxcsr;
                Ok(())
            }
            Err(reserved) => Err(reserved),
        }
    }

    /// XMM レジスタ `index`。
    ///
    /// # 契約
    /// - 前: `index` は 0 から 7 @flux
    /// - 後: XMM(`index`) の値 @test(sse_instructions_match_the_cpu)
    #[must_use]
    pub fn reg(&self, index: RegBits) -> u128 {
        self.xmm.get(crate::u8_to_usize(index)).copied().absent(Absent::PastEnd, 0)
    }

    /// XMM レジスタ `index` へ書く。
    ///
    /// # 契約
    /// - 前: `index` は 0 から 7 @flux
    /// - 後: XMM(`index`) が `value` @test(sse_instructions_match_the_cpu)
    #[flux_rs::spec(fn(&mut Self, index: RegBits, value: u128))]
    pub fn set_xmm(&mut self, index: RegBits, value: u128) {
        if let Some(slot) = self.xmm.get_mut(crate::u8_to_usize(index)) {
            *slot = value;
        }
    }

    /// 二つの 128 ビットの値から一つを作る命令: XMM `dst` を、二つ目のオペランド `src` との演算 `op` の値にする。
    ///
    /// # 契約
    /// - 前: RCP・RSQRT は単精度 @caller
    /// - 拒む: 隠していない例外があれば、その例外 (#XM。フラグは立てた後、XMM は変えない)
    /// - 後: 起きた例外を MXCSR のフラグへ足し、XMM `dst` を結果にした (スカラーの上の欄はそのまま) @test(sse_instructions_match_the_cpu) @test(sake-ssa::ssa lift::sse_blocks_match_the_reference)
    /// - 失敗: 変えうる self.mxcsr — #XM でも起きた例外のフラグは立つ @test(sse_unmasked_exceptions_match_the_cpu)
    #[flux_rs::spec(fn(&mut Self, Binary, dst: RegBits, u128) -> Result<(), Exceptions>)]
    pub fn binary(&mut self, op: Binary, dst: RegBits, src: u128) -> Result<(), Exceptions> {
        let value = self.mxcsr.binary(op, Operands { a: self.reg(dst), b: src })?;
        self.set_xmm(dst, value);
        Ok(())
    }

    /// COMISS・COMISD (`signaling`)・UCOMISS・UCOMISD: XMM `a` の最下位の欄と、二つ目のオペランド `b` の最下位の欄を比べたフラグの変更。
    ///
    /// # 契約
    /// - 拒む: 隠していない例外があれば、その例外 (#XM。フラグは立てた後)
    /// - 後: 起きた例外を MXCSR のフラグへ足し、[`Mxcsr::compare_flags`] の更新を返す @test(sse_instructions_match_the_cpu)
    /// - 失敗: 変えうる self.mxcsr — #XM でも起きた例外のフラグは立つ @test(sse_unmasked_exceptions_match_the_cpu)
    #[flux_rs::spec(fn(&mut Self, Size, bool, a: RegBits, u128) -> Result<Update, Exceptions>)]
    pub fn compare_flags(&mut self, size: Size, signaling: bool, a: RegBits, b: u128) -> Result<Update, Exceptions> {
        self.mxcsr.compare_flags(size, signaling, Operands { a: self.reg(a), b })
    }

    /// CVTSI2SS・CVTSI2SD: XMM `dst` の最下位の欄を、符号付きの 32 ビットの整数 `value` を丸めた値にする。
    ///
    /// # 契約
    /// - 拒む: 隠していない例外 (不正確) があれば、その例外 (#XM。フラグは立てた後、XMM は変えない)
    /// - 後: 起きた例外を MXCSR のフラグへ足し、XMM `dst` の最下位の欄を変換した値にした (上の欄はそのまま) @test(sse_instructions_match_the_cpu)
    /// - 失敗: 変えうる self.mxcsr — #XM でも起きた例外のフラグは立つ @test(sse_unmasked_exceptions_match_the_cpu)
    #[flux_rs::spec(fn(&mut Self, Size, dst: RegBits, u32) -> Result<(), Exceptions>)]
    pub fn from_int(&mut self, size: Size, dst: RegBits, value: u32) -> Result<(), Exceptions> {
        let bits = self.mxcsr.from_int(size, i64::from(i32::from_ne_bytes(value.to_ne_bytes())))?;
        self.set_xmm(dst, lanes::with_lane(self.reg(dst), lanes::width(size).1, 0, bits));
        Ok(())
    }

    /// CVTDQ2PD: XMM `dst` の二つの倍精度の欄を、符号付きの 32 ビットの整数 `values` (下位から) の値にする。32 ビットの整数は
    /// 倍精度で常に正確なので、例外は起きず MXCSR は変わらない。
    ///
    /// # 契約
    /// - 後: XMM `dst` の欄 i を `values[i]` と等しい倍精度の値にした @test(sake-ssa::ssa lift::sse_blocks_match_the_reference)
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
    /// - 失敗: 変えうる self.mxcsr — #XM でも起きた例外のフラグは立つ @test(sse_unmasked_exceptions_match_the_cpu)
    #[flux_rs::spec(fn(&mut Self, Size, Fraction, u64) -> Result<u32, Exceptions>)]
    pub fn to_int(&mut self, size: Size, fraction: Fraction, bits: u64) -> Result<u32, Exceptions> {
        Ok(crate::alu::low32(self.mxcsr.to_int(size, fraction, bits, IntWidth::Dword)?))
    }

    /// CVTPS2PI・CVTTPS2PI: 二つの単精度の値 `pair` (下位の 32 ビットが下位の欄) を二つの符号付きの 32 ビットの整数にする。
    ///
    /// # 契約
    /// - 拒む: 隠していない例外があれば、その例外 (#XM。フラグは立てた後)
    /// - 後: 両方の欄の例外をまとめて MXCSR のフラグへ足し、変換した二つの値 (下位の欄が下位。範囲の外と NaN は 0x80000000) を返す @test(conversions_between_mmx_and_xmm_match_the_reference)
    /// - 失敗: 変えうる self.mxcsr — #XM でも起きた例外のフラグは立つ @test(conversions_between_mmx_and_xmm_match_the_reference)
    pub fn to_int_pair(&mut self, fraction: Fraction, pair: u64) -> Result<u64, Exceptions> {
        let ints = self.mxcsr.binary(Binary::Convert(Convert::SinglesToInts(fraction)), Operands { a: 0, b: u128::from(pair) })?;
        Ok(crate::f80::low(ints))
    }
}

#[cfg(test)]
mod tests;

mod mxcsr;
pub use self::mxcsr::{ReservedMxcsr, Mxcsr};
