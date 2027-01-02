//! SSE・SSE2 の命令の作用。
//!
//! 浮動小数点の演算は欄ごとに例外を隠したときの値を求め ([`crate::ieee`])、例外を Intel SDM 11.5 の順で決める:
//! どの欄かの計算の前の例外 (IE・DE・ZE) を隠していなければ、計算の後の例外は調べずに #XM。そうでなければ
//! 計算の後の例外 (OE・UE・PE) を足し、隠していないものがあれば #XM。#XM では XMM も書き込みも命令の前のままで、
//! MXCSR のフラグだけが立つ。

mod arith;
mod mmx;
mod moves;

use sake_isa::{Operands, Alignment};
use sake_num::{Absent, Clamped, OrAbsent as _};
use crate::ieee::Ieee;
use crate::inst::sse::{Binary, Count, Lane, Sse as Op, Xmm};
use crate::inst::{MemRef, Place, Trap};
use crate::sse::Sse;
use crate::state::{RegBits, Width};

use super::{Bus, Ctx, Done, Exit, Saved, Store, address_of};
use crate::sse::lanes::{lane, move_mask, shift_bytes, with_lane};

/// 隠していない SSE の例外 `raised` の #XM。
const fn simd_error(raised: crate::f80::Exceptions) -> Exit {
    Exit::Trap(Trap::SimdError(raised))
}

impl<B: Bus> Ctx<'_, B> {
    /// この命令が書く SSE の状態。初めて触れるときは命令の前の状態の写し。
    fn simd(&mut self) -> &mut Sse {
        let old = self.old;
        self.sse.get_or_insert(old.sse)
    }

    /// メモリのオペランドの番地。`alignment` が `Sixteen` なら 16 の倍数を求める。
    fn simd_address(&self, mem: MemRef, alignment: Alignment) -> Result<u32, Exit> {
        let addr = address_of(self.old, mem);
        if alignment == Alignment::Sixteen && addr & 15 != 0 {
            return Err(Exit::Trap(Trap::Protection));
        }
        Ok(addr)
    }

    /// オペランドを読む: レジスタなら 128 ビット全て、メモリなら `bytes` バイト (上は 0)。
    #[flux_rs::spec(fn(&mut Self, Xmm, bytes: u8{bytes <= 16}, Alignment) -> Result<u128, Exit>)]
    fn xmm(&mut self, src: Xmm, bytes: u8, alignment: Alignment) -> Result<u128, Exit> {
        match src {
            Xmm::Reg(reg) => Ok(self.old.sse.reg(reg)),
            Xmm::Mem(mem) => {
                let addr = self.simd_address(mem, alignment)?;
                let mut data = [0u8; 16];
                self.bus.load(addr, data.get_mut(..usize::from(bytes)).absent(Absent::PastEnd, &mut [])).map_err(Exit::Fault)?;
                Ok(u128::from_le_bytes(data))
            }
        }
    }

    /// メモリへ `value` の下位 `bytes` バイトを書く書き込み。
    #[flux_rs::spec(fn(&Self, MemRef, u128, bytes: u8{bytes <= 16}, Alignment) -> Result<Store, Exit>)]
    fn simd_store(&self, mem: MemRef, value: u128, bytes: u8, alignment: Alignment) -> Result<Store, Exit> {
        let addr = self.simd_address(mem, alignment)?;
        let data = value.to_le_bytes();
        Ok(Store::bytes(addr, data.get(..usize::from(bytes)).absent(Absent::PastEnd, &data)))
    }

    /// 欄ごとの結果の例外を決め、MXCSR のフラグを立てる ([`crate::sse::Mxcsr::settle`])。
    #[flux_rs::spec(fn(&mut Self, &[Ieee]) -> Result<(), Exit>)]
    fn settle(&mut self, results: &[Ieee]) -> Result<(), Exit> {
        let sse = self.simd();
        sse.mxcsr.settle(results).map_err(simd_error)
    }

    /// 二つのオペランドの演算 `op` の値を `dst` へ書く。
    fn binary(&mut self, op: Binary, dst: RegBits, src: Xmm) -> Result<Done, Exit> {
        let b = self.xmm(src, op.bytes(), Alignment::of_operand(op.bytes()))?;
        self.binary_with(op, dst, b)
    }

    /// 二つ目のオペランドの値が `b` の演算 `op` の値を `dst` へ書く。
    #[flux_rs::spec(fn(&mut Self, Binary, RegBits, u128) -> Result<Done, Exit>)]
    fn binary_with(&mut self, op: Binary, dst: RegBits, b: u128) -> Result<Done, Exit> {
        let a = self.old.sse.reg(dst);
        let value = self.simd().mxcsr.binary(op, Operands { a, b }).map_err(simd_error)?;
        Ok(self.write_xmm(dst, value))
    }

    /// 写しの XMM `dst` を `value` にする。
    #[flux_rs::spec(fn(&mut Self, RegBits, u128) -> Done)]
    fn write_xmm(&mut self, dst: RegBits, value: u128) -> Done {
        self.simd().set_xmm(dst, value);
        Done::NOTHING
    }

    /// 欄ごとの結果 `results` の例外を決めてから、写しの XMM `dst` を `value` にする。
    #[flux_rs::spec(fn(&mut Self, RegBits, u128, &[Ieee]) -> Result<Done, Exit>)]
    fn settle_into(&mut self, dst: RegBits, value: u128, results: &[Ieee]) -> Result<Done, Exit> {
        self.settle(results)?;
        Ok(self.write_xmm(dst, value))
    }

    /// # 契約
    /// - 拒む: 揃った番地を求めるオペランドが揃っていなければ #GP (LDMXCSR・FXRSTOR の予約のビットも)、メモリを読めなければ `Fault`、隠していない例外は #XM
    /// - 後: SSE・SSE2 の命令 `op` の作用を写しに書き、メモリへの書き込みを返す @test(sse_instructions_match_the_cpu)
    /// - 失敗: 変えうる self — 写しの上の途中の変更と Bus の失敗の理由。step は誤りのとき写しを捨てる (#XM では MXCSR だけを書く)
    #[inline(never)]
    pub(super) fn sse(&mut self, op: Op) -> Result<Done, Exit> {
        match op {
            Op::Move { alignment, way, xmm, other } => {
                let (dst, src) = way.ends(xmm, other);
                let value = self.xmm(src, 16, alignment)?;
                self.put_xmm(dst, value, 16, alignment)
            }
            Op::MoveScalar { size, way, xmm, other } => {
                let (dst, src) = way.ends(xmm, other);
                self.move_scalar(size, dst, src)
            }
            Op::MoveHalf { half, xmm, other } => self.move_half(half, xmm, other),
            Op::MoveToXmm { xmm, src } => {
                let value = self.read(Width::W32, src)?;
                Ok(self.write_xmm(xmm, u128::from(value)))
            }
            Op::MoveFromXmm { dst, xmm } => {
                let value = u32::clamped(lane(self.old.sse.reg(xmm), Lane::D, 0));
                Ok(Done::store(self.write(Width::W32, dst, value)))
            }
            Op::MoveQuad { way, xmm, other } => {
                let (dst, src) = way.ends(xmm, other);
                let value = u128::from(lane(self.xmm(src, 8, Alignment::Any)?, Lane::Q, 0));
                self.put_xmm(dst, value, 8, Alignment::Any)
            }
            Op::StoreInt { dst, src } => {
                let value = self.old.part(src);
                Ok(Done::store(self.write(Width::W32, Place::Mem(dst), value)))
            }
            Op::Float { op, lanes, dst, src } => self.binary(Binary::Float(op, lanes), dst, src),
            Op::Bits { op, dst, src } => self.binary(Binary::Bits(op), dst, src),
            Op::CompareFlags { size, signaling, a, b } => self.simd_compare_flags(size, signaling, a, b),
            Op::Resize { from, dst, src } => self.binary(Binary::Resize(from), dst, src),
            Op::Convert { kind, dst, src } => self.binary(Binary::Convert(kind), dst, src),
            Op::ConvertFromInt { size, dst, src } => self.convert_from_int(size, dst, src),
            Op::ConvertToInt { size, fraction, dst, src } => self.convert_to_int(size, fraction, dst, src),
            Op::Int { op, lane, dst, src } => self.binary(Binary::Int(op, lane), dst, src),
            Op::Mix { op, dst, src } => self.binary(Binary::Mix(op), dst, src),
            Op::Shift { op, lane, dst, count: Count::Imm(count) } => self.binary_with(Binary::Shift(op, lane), dst, u128::from(count)),
            Op::Shift { op, lane, dst, count: Count::Xmm(src) } => self.binary(Binary::Shift(op, lane), dst, src),
            Op::ShiftBytes { left, dst, count } => {
                let value = shift_bytes(left, self.old.sse.reg(dst), count);
                Ok(self.write_xmm(dst, value))
            }
            Op::Shuffle { kind, order, dst, src } => self.binary(Binary::Shuffle(kind, order), dst, src),
            Op::Sse3 { op, dst, src } => self.binary(Binary::Sse3(op), dst, src),
            Op::MoveMask { lane: width, dst, src } => {
                self.next.set_part(dst, move_mask(width, self.old.sse.reg(src)));
                Ok(Done::NOTHING)
            }
            Op::ExtractWord { dst, src, index } => {
                let value = lane(self.old.sse.reg(src), Lane::W, u32::from(index & 7));
                self.next.set_part(dst, u32::clamped(value));
                Ok(Done::NOTHING)
            }
            Op::InsertWord { dst, src, index } => {
                let value = self.read(Width::W16, src)?;
                let result = with_lane(self.old.sse.reg(dst), Lane::W, u32::from(index & 7), u64::from(value & 0xFFFF));
                Ok(self.write_xmm(dst, result))
            }
            Op::MaskedStore { src, mask, at } => Ok(self.masked_store(src, mask, at)),
            Op::LoadControl(mem) => {
                let value = self.read(Width::W32, Place::Mem(mem))?;
                self.simd().set_mxcsr(value).map_err(|_| Exit::Trap(Trap::Protection))?;
                Ok(Done::NOTHING)
            }
            Op::StoreControl(mem) => {
                let value = self.old.sse.mxcsr();
                Ok(Done::store(self.write(Width::W32, Place::Mem(mem), value)))
            }
            Op::SaveAll(mem) => {
                let addr = self.simd_address(mem, Alignment::Sixteen)?;
                Ok(Done::saved(Saved::Fx { addr }))
            }
            Op::RestoreAll(mem) => self.restore_all(mem),
            Op::Hint => Ok(Done::NOTHING),
            Op::Flush(mem) => {
                let _ = self.read(Width::W8, Place::Mem(mem))?;
                Ok(Done::NOTHING)
            }
        }
    }

    /// XMM レジスタかメモリへ書く (メモリへは `bytes` バイト、レジスタへは 128 ビットの `value`)。
    #[flux_rs::spec(fn(&mut Self, Xmm, u128, bytes: u8{bytes <= 16}, Alignment) -> Result<Done, Exit>)]
    fn put_xmm(&mut self, dst: Xmm, value: u128, bytes: u8, alignment: Alignment) -> Result<Done, Exit> {
        match dst {
            Xmm::Reg(reg) => {
                self.simd().set_xmm(reg, value);
                Ok(Done::NOTHING)
            }
            Xmm::Mem(mem) => Ok(Done::store(Some(self.simd_store(mem, value, bytes, alignment)?))),
        }
    }
}
