//! SSE の状態: 8 つの 128 ビットの XMM レジスタと MXCSR (制御と状態のレジスタ)。
//!
//! MXCSR のビット: 0 から 5 は起きた例外のフラグ (IE DE ZE OE UE PE、x87 の状態語と同じ並び)、6 は DAZ、
//! 7 から 12 は例外の隠し (並びはフラグと同じ)、13・14 は丸めの方向 (x87 の RC と同じ番号)、15 は FTZ。
//! 16 から 31 は予約で、立てて書くと #GP。

use sake_num::{Absent, OrAbsent as _};

use crate::alu::Update;
use crate::f80::{Exceptions, Rounding};
use crate::ieee::{self, Ieee, IntWidth, Mode, Size};
use crate::inst::sse::{Binary, Convert, Float};
use crate::state::RegBits;

pub mod lanes;
pub(crate) mod binary;

/// MXCSR の電源投入の値 (全ての例外を隠し、近い方へ丸める)。Windows のスレッドもこの値で始まる。
pub const MXCSR_INIT: u32 = 0x1F80;
/// MXCSR の書けるビット (FXSAVE が書く MXCSR_MASK。DAZ を持つ)。書けるビットは下位 16 ビットちょうどなので、
/// [`Mxcsr`] は u16 で持ち、予約のビットを立てた値は型で持てない。
pub const MXCSR_MASK: u32 = 0xFFFF;
const _: () = assert!(MXCSR_MASK == 0xFFFF, "MXCSR の書けるビットが u16 に収まらない (Mxcsr の欄の型を見直す)");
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
pub fn float(op: Float, size: Size, a: u64, b: u64, mode: Mode) -> Ieee {
    let single = || crate::alu::low32(b);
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

/// MXCSR の値 (予約のビット 16 から 31 は型で持てない)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, sake_save::Save)]
#[save(transparent)]
pub struct Mxcsr(u16);

impl Mxcsr {
    /// 電源投入の後の値 ([`MXCSR_INIT`])。
    pub const INIT: Mxcsr = Mxcsr(INIT_BITS);

    /// # 契約
    /// - 後: 書けるビットが `bits` の値 @test(sake-cpu::ieee mxcsr_bits_decide_rounding_flush_and_daz)
    ///
    /// 篩型で絞らない: MXCSR の書けるビットは u16 の全ての値をとる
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
    ///
    /// 篩型で絞らない: MXCSR の書けるビットは u16 の全ての値をとる
    #[must_use]
    pub const fn bits(&self) -> u16 {
        self.0
    }

    /// 32 ビットの値 (STMXCSR が書く。予約のビットは 0)。
    ///
    /// # 契約
    /// - 後: 予約のビットが 0 の値 @test(sake-cpu::ieee mxcsr_bits_decide_rounding_flush_and_daz)
    ///
    /// 篩型で絞らない: 予約のビットは常に 0 だが、ビットの並びとして読む値で、数としての範囲に意味は無い
    #[must_use]
    pub fn get(&self) -> u32 {
        u32::from(self.0)
    }

    /// 演算の丸め方 (方向・FTZ・DAZ)。FTZ は下位桁あふれを隠しているときだけ効く。
    ///
    /// # 契約
    /// - 後: MXCSR の RC の方向、FTZ が立ち下位桁あふれを隠していれば flush、DAZ が立っていれば daz @test(sse_instructions_match_the_cpu)
    #[must_use]
    pub const fn mode(&self) -> Mode {
        let rounding = Rounding::from_control((self.0 >> 3) & 0xC00);
        let flush = self.0 & FTZ != 0 && self.masked().contains(Exceptions::UNDERFLOW);
        Mode { rounding, flush, daz: self.0 & DAZ != 0 }
    }

    /// 隠している例外。
    ///
    /// # 契約
    /// - 後: MXCSR のビット 7 から 12 の例外 @test(sse_instructions_match_the_cpu)
    #[must_use]
    pub const fn masked(&self) -> Exceptions {
        Exceptions::from_bits((self.0 >> MASK_SHIFT) & 0x3F)
    }

    /// 例外のフラグを立てる (前からのフラグは残る)。
    ///
    /// # 契約
    /// - 後: MXCSR の例外のフラグに `raised` を加えたもの @test(sse_unmasked_exceptions_match_the_cpu)
    /// - 変える: self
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
    /// - 変える: self
    /// - 失敗: 変えうる self — #XM でも起きた例外のフラグは立つ @test(sse_unmasked_exceptions_match_the_cpu)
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

    /// 符号付きの整数 `value` を、大きさ `size` へ丸めたビット (CVTSI2SS・CVTSI2SD)。
    ///
    /// # 契約
    /// - 拒む: 隠していない例外 (不正確) があれば、その例外 (#XM。フラグは立てた後)
    /// - 後: 起きた例外をフラグへ足し、丸めた値のビット (大きさの上は 0) を返す @test(sse_instructions_match_the_cpu) @test(random_instructions_match_the_cpu)
    /// - 変える: self
    /// - 失敗: 変えうる self — #XM でも起きた例外のフラグは立つ @test(sse_unmasked_exceptions_match_the_cpu)
    ///
    /// 篩型で絞らない: 値は生のビットの並び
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
    /// - 変える: self
    /// - 失敗: 変えうる self — #XM でも起きた例外のフラグは立つ @test(sse_unmasked_exceptions_match_the_cpu)
    ///
    /// 篩型で絞らない: `bits` は生の並びで、結果の整数も範囲の外は符号のビットと全幅を使う
    #[flux_rs::spec(fn(&mut Self, Size, bool, u64, IntWidth) -> Result<u64, Exceptions>)]
    pub fn to_int(&mut self, size: Size, truncate: bool, bits: u64, width: IntWidth) -> Result<u64, Exceptions> {
        let (result, raised) = ieee::to_int(size, bits & lane_mask(size), self.mode(), truncate, width);
        self.settle(&[Ieee::exact(0, raised)])?;
        Ok(result)
    }
}

/// SSE の状態。
#[derive(Clone, Copy, Debug, PartialEq, Eq, sake_save::Save)]
pub struct Sse {
    /// XMM0 から XMM7 (小さい順のバイトの 128 ビットの値)。
    #[save(1)]
    pub xmm: [u128; 8],
    /// MXCSR。
    #[save(2)]
    pub(crate) mxcsr: Mxcsr,
}

impl Sse {
    /// 電源投入の後の状態 (XMM は 0、MXCSR は [`MXCSR_INIT`])。
    pub const INIT: Sse = Sse { xmm: [0; 8], mxcsr: Mxcsr::INIT };

    /// MXCSR。
    ///
    /// # 契約
    /// - 後: MXCSR (予約のビットは 0) @test(sse_instructions_match_the_cpu)
    ///
    /// 篩型で絞らない: 予約のビットは常に 0 (65536 未満) だが、その維持はビットごとの OR に依存し、ビット演算の値は篩型に載らない
    #[must_use]
    pub fn mxcsr(&self) -> u32 {
        self.mxcsr.get()
    }

    /// MXCSR の書けるビット (予約のビットを持たない値)。
    ///
    /// # 契約
    /// - 後: MXCSR の下位 16 ビット (上位は常に 0) @test(mxcsr_bits_decide_rounding_flush_and_daz)
    ///
    /// 篩型で絞らない: MXCSR の書けるビットは u16 の全ての値をとる
    #[must_use]
    pub const fn mxcsr_bits(&self) -> u16 {
        self.mxcsr.bits()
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
        self.mxcsr = Mxcsr::from_bits(bits);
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
    /// - 変える: self.xmm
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
    /// - 変える: self.mxcsr, self.xmm
    /// - 失敗: 変えうる self.mxcsr — #XM でも起きた例外のフラグは立つ @test(sse_unmasked_exceptions_match_the_cpu)
    #[flux_rs::spec(fn(&mut Self, Binary, dst: RegBits, u128) -> Result<(), Exceptions>)]
    pub fn binary(&mut self, op: Binary, dst: RegBits, src: u128) -> Result<(), Exceptions> {
        let value = self.mxcsr.binary(op, self.reg(dst), src)?;
        self.set_xmm(dst, value);
        Ok(())
    }

    /// COMISS・COMISD (`signaling`)・UCOMISS・UCOMISD: XMM `a` の最下位の欄と、二つ目のオペランド `b` の最下位の欄を比べたフラグの変更。
    ///
    /// # 契約
    /// - 拒む: 隠していない例外があれば、その例外 (#XM。フラグは立てた後)
    /// - 後: 起きた例外を MXCSR のフラグへ足し、[`Mxcsr::compare_flags`] の更新を返す @test(sse_instructions_match_the_cpu)
    /// - 変える: self.mxcsr
    /// - 失敗: 変えうる self.mxcsr — #XM でも起きた例外のフラグは立つ @test(sse_unmasked_exceptions_match_the_cpu)
    ///
    /// 篩型で絞らない: `b` は生のビットの並び
    #[flux_rs::spec(fn(&mut Self, Size, bool, a: RegBits, u128) -> Result<Update, Exceptions>)]
    pub fn compare_flags(&mut self, size: Size, signaling: bool, a: RegBits, b: u128) -> Result<Update, Exceptions> {
        self.mxcsr.compare_flags(size, signaling, self.reg(a), b)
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
        let bits = self.mxcsr.from_int(size, i64::from(i32::from_ne_bytes(value.to_ne_bytes())))?;
        self.set_xmm(dst, lanes::with_lane(self.reg(dst), lanes::width(size).1, 0, bits));
        Ok(())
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
        Ok(crate::alu::low32(self.mxcsr.to_int(size, truncate, bits, IntWidth::Dword)?))
    }

    /// CVTPS2PI・CVTTPS2PI: 二つの単精度の値 `pair` (下位の 32 ビットが下位の欄) を二つの符号付きの 32 ビットの整数にする。
    ///
    /// # 契約
    /// - 拒む: 隠していない例外があれば、その例外 (#XM。フラグは立てた後)
    /// - 後: 両方の欄の例外をまとめて MXCSR のフラグへ足し、変換した二つの値 (下位の欄が下位。範囲の外と NaN は 0x80000000) を返す @test(conversions_between_mmx_and_xmm_match_the_reference)
    /// - 変える: self.mxcsr
    /// - 失敗: 変えうる self.mxcsr — #XM でも起きた例外のフラグは立つ @test(conversions_between_mmx_and_xmm_match_the_reference)
    ///
    /// 篩型で絞らない: `pair` は生のビットの並び
    pub fn to_int_pair(&mut self, truncate: bool, pair: u64) -> Result<u64, Exceptions> {
        let ints = self.mxcsr.binary(Binary::Convert(Convert::SinglesToInts(truncate)), 0, u128::from(pair))?;
        Ok(crate::f80::low(ints))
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
