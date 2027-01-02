//! VEX の SIMD の命令の作用。演算は 128 ビットずつの欄に SSE の演算を当てる。

mod other;

use sake_isa::{Addr64, Alignment, Bus, Operands};
use sake_cpu::inst::sse::Binary;

use crate::inst::avx::{Avx, Lanewise, Length, Way};
use crate::inst::sse::Xmm;
use crate::inst::{MemRef, Trap};
use crate::state::XmmReg;

use super::sse::simd_error;
use super::{Ctx, Done, Exit, Store, linear};

/// 256 ビットの値 (下の半分と上の半分)。
#[derive(Clone, Copy)]
struct Halves {
    low: u128,
    high: u128,
}

impl Halves {
    fn to_bytes(self) -> [u8; 32] {
        let mut bytes = [0; 32];
        let value = self.low.to_le_bytes().into_iter().chain(self.high.to_le_bytes());
        bytes.iter_mut().zip(value).for_each(|(to, from)| *to = from);
        bytes
    }

    fn from_bytes(bytes: [u8; 32]) -> Halves {
        let (mut low, mut high) = ([0; 16], [0; 16]);
        low.iter_mut().chain(&mut high).zip(bytes).for_each(|(to, from)| *to = from);
        Halves { low: u128::from_le_bytes(low), high: u128::from_le_bytes(high) }
    }
}

impl<B: Bus<Addr64>> Ctx<'_, B> {
    pub(super) fn avx(&mut self, op: Avx) -> Result<Done, Exit> {
        match op {
            Avx::Move { aligned, way: Way::Load, length, reg, other } => {
                let value = self.ymm(other, length, aligned)?;
                Ok(self.set_ymm(reg, length, value))
            }
            Avx::Move { aligned, way: Way::Store, length, reg, other } => {
                let value = self.register(reg, length);
                match other {
                    Xmm::Reg(to) => Ok(self.set_ymm(to, length, value)),
                    Xmm::Mem(mem) => {
                        let addr = self.vector_address(mem, length, aligned)?;
                        Ok(Done::store(Some(Store::vector(addr, value.to_bytes(), length.bytes()))))
                    }
                }
            }
            Avx::Lanewise { op, length, dst, first, src } => self.lanewise(op, length, dst, first, src),
            Avx::Float { op, lanes, length, dst, first, src } => self.float(op, lanes, length, dst, first, src),
            Avx::Shuffle { kind, order, length, dst, src } => self.shuffle(Binary::Shuffle(kind, order), length, dst, src),
            Avx::ShiftImmediate { op, lane, length, dst, src, count } => self.shift_immediate(Binary::Shift(op, lane), length, dst, src, count),
            Avx::ShiftBytes { left, length, dst, src, count } => Ok(self.shift_bytes_halves(left, length, dst, src, count)),
            Avx::FromInt { width, dst, src } => self.vector_from_int(width, dst, src),
            Avx::ToInt { width, dst, src } => self.vector_to_int(width, dst, src),
            Avx::MoveQuad { way, reg, other } => self.move_quad(way, reg, other),
            Avx::MoveScalarMemory { size, way, reg, mem } => self.move_scalar_memory(size, way, reg, mem),
            Avx::MoveScalar { size, dst, first, low } => Ok(self.merge_scalar(size, dst, first, low)),
            Avx::MoveMask { lane, length, dst, src } => Ok(self.mask_halves(lane, length, dst, src)),
            Avx::ZeroUpper => {
                self.vector.of(self.old).zero_upper();
                Ok(Done::NOTHING)
            }
            Avx::ZeroAll => {
                self.vector.of(self.old).zero_registers();
                Ok(Done::NOTHING)
            }
        }
    }

    /// VEX の移動のメモリの番地。揃える命令は長さのバイト数の倍数だけを許す。
    fn vector_address(&self, mem: MemRef, length: Length, aligned: bool) -> Result<Addr64, Exit> {
        if aligned && !linear(self.old, self.next.rip, mem).is_multiple_of(u64::from(length.bytes())) {
            return Err(Exit::Trap(Trap::Protection));
        }
        self.simd_address(mem, length.bytes(), Alignment::Any)
    }

    /// レジスタの値。128 ビットの形は上の半分を 0 として読む。
    fn register(&self, reg: XmmReg, length: Length) -> Halves {
        let high = match length {
            Length::Xmm => 0,
            Length::Ymm => self.old.ymm_high(reg),
        };
        Halves { low: self.old.xmm(reg), high }
    }

    /// 長さ `length` のレジスタかメモリのオペランドの値。
    fn ymm(&mut self, src: Xmm, length: Length, aligned: bool) -> Result<Halves, Exit> {
        match src {
            Xmm::Reg(reg) => Ok(self.register(reg, length)),
            Xmm::Mem(mem) => {
                let addr = self.vector_address(mem, length, aligned)?;
                let mut data = [0; 32];
                let (read, _) = data.split_at_mut(usize::from(length.bytes()).min(32));
                self.load_bytes(addr, read)?;
                Ok(Halves::from_bytes(data))
            }
        }
    }

    /// `value` を `dst` へ書く。128 ビットの形は上の半分を 0 にする。
    fn set_ymm(&mut self, dst: XmmReg, length: Length, value: Halves) -> Done {
        let high = match length {
            Length::Xmm => 0,
            Length::Ymm => value.high,
        };
        let vector = self.vector.of(self.old);
        vector.set_xmm(dst, value.low);
        vector.set_ymm_high(dst, high);
        Done::NOTHING
    }

    fn lanewise(&mut self, op: Lanewise, length: Length, dst: XmmReg, first: XmmReg, src: Xmm) -> Result<Done, Exit> {
        let a = self.register(first, length);
        // シフトの数は、長さによらず 128 ビットのオペランドの下の 64 ビットで、二つの半分が同じ数を使う。
        let b = match op {
            Lanewise::Shift(..) => {
                let count = self.ymm(src, Length::Xmm, false)?.low;
                Halves { low: count, high: count }
            }
            Lanewise::Int(..) | Lanewise::Mix(..) | Lanewise::Bits(..) => self.ymm(src, length, false)?,
        };
        let mxcsr = &mut self.vector.of(self.old).mxcsr;
        let op = Binary::from(op);
        let low = mxcsr.binary(op, Operands { a: a.low, b: b.low }).map_err(simd_error)?;
        let high = mxcsr.binary(op, Operands { a: a.high, b: b.high }).map_err(simd_error)?;
        Ok(self.set_ymm(dst, length, Halves { low, high }))
    }
}
