//! MMX の命令の作用 (MM レジスタは x87 の物理的なレジスタの仮数。[`crate::inst::mmx`])。
//!
//! 欄ごとの演算は XMM の形と同じ関数 ([`super::lanes`]) を、上の 64 ビットを 0 にした 128 ビットの値に当て、
//! 結果の下の 64 ビットを取る。MMX の状態に移る命令は、命令を始める前に待っている隠していない x87 の例外が
//! あれば #MF で止まり (状態は変えない)、完了したときだけ TOP を 0、全てのレジスタを空きでなくする。

use sake_isa::{Operands, Alignment};
use crate::alu::Turns;
use crate::ieee::Size;
use crate::inst::mmx::{Mm, MmCount, Mmx};
use crate::inst::sse::{Convert, Lane, Mix, Shuffle, Way, Xmm};
use crate::inst::Trap;
use crate::state::{RegBits, Width};

use crate::f80::low;
use crate::sse::ssse3::ssse3;
use crate::sse::binary::{converted, first};
use crate::sse::lanes::{Span, bits, int, lane, lanewise, mix, move_mask, narrow_to, shift, shuffle, with_lane};
use super::moves::masked;
use crate::exec::{Bus, Ctx, Done, Exit, Store, StoreFault, address_of};

/// MMX の命令のメモリへの書き込み `store` (書けなかったときに x87 の状態に残る変化 `fault`)。
const fn stored(store: Option<Store>, fault: StoreFault) -> Done {
    Done { fault: Some(fault), ..Done::store(store) }
}

impl<B: Bus> Ctx<'_, B> {
    /// MMX の命令 `op` を実行する。
    ///
    /// # 契約
    /// - 拒む: 待つ命令 ([`Mmx::waits`]) で隠していない x87 の例外が待っていれば、その例外の #MF (状態は変えない)。揃った番地を求めるオペランドが揃っていなければ #GP、メモリを読めなければ `Fault`、変換の隠していない例外は #XM
    /// - 後: 命令の作用を写しに書き、メモリへの書き込みを返す。MMX の状態に移る命令 (#XM で止まるときも) ([`Mmx::enters`]) は TOP を 0、全てのレジスタを空きでなくし、EMMS は TOP を 0、全てのレジスタを空きにする @test(mmx_instructions_match_the_cpu) @test(mmx_instructions_enter_the_mmx_state) @test(mmx_waits_raise_the_pending_float_error)
    /// - 失敗: 変えうる self — 写しの上の途中の変更と Bus の失敗の理由。step は誤りのとき写しを捨てる (#XM では MXCSR だけを書く)
    #[inline(never)]
    pub(in crate::exec) fn mmx(&mut self, op: Mmx) -> Result<Done, Exit> {
        if op.waits() && self.old.fpu.pending() {
            return Err(Exit::Trap(Trap::FloatError(self.old.fpu.pending_error())));
        }
        // 移りは命令の作用の前に写しへ書く: 変換の隠していない例外 (#XM) で止まっても、実機は TOP と空きの印を移した
        // 後である (step は #XM のとき MXCSR のフラグと x87 の写しを書く。checks/x86-oracle の mmx_unmasked_exceptions_match_the_cpu)。
        if op.enters() {
            let old = self.old.fpu;
            let _ = self.fpu.get_or_insert(old).enter_mmx();
        }
        self.mmx_effect(op)
    }

    /// MM レジスタかメモリの 64 ビット (メモリは揃っていなくてよい)。
    #[flux_rs::spec(fn(&mut Self, Mm) -> Result<u64, Exit>)]
    fn mm(&mut self, src: Mm) -> Result<u64, Exit> {
        match src {
            Mm::Reg(reg) => Ok(self.old.fpu.mm(reg)),
            Mm::Mem(mem) => Ok(low(self.xmm(Xmm::Mem(mem), 8, Alignment::Any)?)),
        }
    }

    /// 写しの MM`dst` を `value` にする (MMX の状態に移る)。
    #[flux_rs::spec(fn(&mut Self, RegBits, u64) -> Done)]
    fn write_mm(&mut self, dst: RegBits, value: u64) -> Done {
        let old = self.old.fpu;
        self.fpu.get_or_insert(old).enter_mmx().set(dst, value);
        Done::NOTHING
    }

    /// 二つのオペランド (一つ目は MM、二つ目は MM かメモリ) の値を、上の 64 ビットを 0 にした 128 ビットで。
    #[flux_rs::spec(fn(&mut Self, RegBits, Mm) -> Result<(u128, u128), Exit>)]
    fn mm_pair(&mut self, dst: RegBits, src: Mm) -> Result<(u128, u128), Exit> {
        let b = self.mm(src)?;
        Ok((u128::from(self.old.fpu.mm(dst)), u128::from(b)))
    }

    /// MMX の命令の、x87 の状態の移りを除いた作用。
    fn mmx_effect(&mut self, op: Mmx) -> Result<Done, Exit> {
        match op {
            Mmx::MoveToMm { mm, src } => {
                let value = self.read(Width::W32, src)?;
                Ok(self.write_mm(mm, u64::from(value)))
            }
            Mmx::MoveFromMm { dst, mm } => {
                let value = crate::alu::low32(self.old.fpu.mm(mm));
                Ok(stored(self.write(Width::W32, dst, value), StoreFault::Top))
            }
            Mmx::Move { way: Way::Load, mm, other } => {
                let value = self.mm(other)?;
                Ok(self.write_mm(mm, value))
            }
            Mmx::Move { way: Way::Store, mm, other } => {
                let value = self.old.fpu.mm(mm);
                match other {
                    Mm::Reg(reg) => Ok(self.write_mm(reg, value)),
                    Mm::Mem(mem) => Ok(stored(Some(self.simd_store(mem, u128::from(value), 8, Alignment::Any)?), StoreFault::Top)),
                }
            }
            Mmx::Int { op, lane: width, dst, src } => {
                let (a, b) = self.mm_pair(dst, src)?;
                Ok(self.write_mm(dst, low(lanewise(width, Operands { a, b }, |x, y| int(op, width, Operands { a: x, b: y })))))
            }
            Mmx::Bits { op, dst, src } => {
                let (a, b) = self.mm_pair(dst, src)?;
                Ok(self.write_mm(dst, low(bits(op, a, b))))
            }
            Mmx::Mix { op, dst, src } => {
                let (a, b) = match (op, src) {
                    // PUNPCKL の下の半分だけを使う形は、メモリから 4 バイトしか読まない (XMM の形と違う)。
                    (Mix::UnpackLow(_), Mm::Mem(mem)) => (u128::from(self.old.fpu.mm(dst)), self.xmm(Xmm::Mem(mem), 4, Alignment::Any)?),
                    _ => self.mm_pair(dst, src)?,
                };
                Ok(self.write_mm(dst, low(mix(op, Span::Mm, a, b))))
            }
            Mmx::Shift { op, lane: width, dst, count } => {
                let count = match count {
                    MmCount::Imm(imm) => u64::from(imm),
                    MmCount::Mm(src) => self.mm(src)?,
                };
                let value = lanewise(width, Operands { a: u128::from(self.old.fpu.mm(dst)), b: 0 }, |x, _| shift(op, width, x, Turns(count)));
                Ok(self.write_mm(dst, low(value)))
            }
            Mmx::Shuffle { order, dst, src } => {
                let b = self.mm(src)?;
                Ok(self.write_mm(dst, low(shuffle(Shuffle::LowWords, order, 0, u128::from(b)))))
            }
            Mmx::MoveMask { dst, src } => {
                self.next.set_part(dst, move_mask(Lane::B, u128::from(self.old.fpu.mm(src))));
                Ok(Done::NOTHING)
            }
            Mmx::ExtractWord { dst, src, index } => {
                let value = lane(u128::from(self.old.fpu.mm(src)), Lane::W, u32::from(index & 3));
                self.next.set_part(dst, crate::alu::low32(value));
                Ok(Done::NOTHING)
            }
            Mmx::InsertWord { dst, src, index } => {
                let value = self.read(Width::W16, src)?;
                let result = with_lane(u128::from(self.old.fpu.mm(dst)), Lane::W, u32::from(index & 3), u64::from(value & 0xFFFF));
                Ok(self.write_mm(dst, low(result)))
            }
            Mmx::MaskedStore { src, mask, at } => {
                let done = masked(&self.old.fpu.mm(src).to_le_bytes(), &self.old.fpu.mm(mask).to_le_bytes(), address_of(self.old, at));
                Ok(Done { fault: Some(StoreFault::Enter), ..done })
            }
            Mmx::ToXmm { xmm, mm } => {
                let value = self.old.fpu.mm(mm);
                Ok(self.write_xmm(xmm, u128::from(value)))
            }
            Mmx::FromXmm { mm, xmm } => {
                let value = low(self.old.sse.reg(xmm));
                Ok(self.write_mm(mm, value))
            }
            Mmx::FromInts { size, dst, src } => {
                let ints = u128::from(self.mm(src)?);
                let old = self.old.sse.reg(dst);
                let (kind, span) = match size {
                    // CVTPI2PS: 下の 2 つの欄だけを書き、上の 64 ビットは一つ目のオペランドのまま (上の欄の 0 の変換は例外を起こさない)。
                    Size::Single => (Convert::IntsToSingles, Span::Mm),
                    Size::Double => (Convert::IntsToDoubles, Span::Xmm),
                };
                let (value, results, count) = converted(kind, ints, self.old.sse.mxcsr.mode());
                let kept = old & !narrow_to(span, u128::MAX);
                self.settle_into(dst, narrow_to(span, value) | kept, first(&results, count))
            }
            Mmx::ToInts { size, fraction, dst, src } => {
                let kind = match size {
                    Size::Single => Convert::SinglesToInts(fraction),
                    Size::Double => Convert::DoublesToInts(fraction),
                };
                // CVTPS2PI はメモリから 8 バイトを読み、XMM からも下の 2 つの欄だけを変換する (上の欄は 0 にして変換に混ぜない)。
                let value = match size {
                    Size::Single => narrow_to(Span::Mm, self.xmm(src, 8, Alignment::Any)?),
                    Size::Double => self.xmm(src, 16, Alignment::Sixteen)?,
                };
                let (ints, results, count) = converted(kind, value, self.old.sse.mxcsr.mode());
                self.settle(first(&results, count))?;
                Ok(self.write_mm(dst, low(ints)))
            }
            Mmx::Ssse3 { op, dst, src } => {
                let (a, b) = self.mm_pair(dst, src)?;
                Ok(self.write_mm(dst, ssse3(op, low(a), low(b))))
            }
            Mmx::Empty => {
                let old = self.old.fpu;
                self.fpu.get_or_insert(old).leave_mmx();
                Ok(Done::NOTHING)
            }
        }
    }
}
