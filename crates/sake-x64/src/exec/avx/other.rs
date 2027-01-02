//! VEX の浮動小数点の演算、並べ替え、即値のシフト、半端な大きさの移動。

use sake_cpu::ieee::Size;
use sake_cpu::sse::lanes::{count, lane, move_mask, shift_bytes, width as scalar, with_lane};
use sake_isa::{Addr64, Alignment, Bus, Operands};

use crate::inst::avx::{Float, Lane, Lanes, Length, Way};
use crate::inst::sse::{Binary, Xmm};
use crate::inst::{MemRef, Place};
use crate::state::{Reg, Width, XmmReg};

use super::super::sse::simd_error;
use super::super::{Ctx, Done, Exit};
use super::Halves;

impl<B: Bus<Addr64>> Ctx<'_, B> {
    pub(super) fn float(&mut self, op: Float, lanes: Lanes, length: Length, dst: XmmReg, first: XmmReg, src: Xmm) -> Result<Done, Exit> {
        let a = self.register(first, length);
        let b = match lanes {
            Lanes::Ps | Lanes::Pd => self.ymm(src, length, false)?,
            Lanes::Ss | Lanes::Sd => Halves { low: self.xmm(src, Binary::Float(op, lanes).bytes(), Alignment::Any)?, high: 0 },
        };
        let mxcsr = &mut self.vector.of(self.old).mxcsr;
        let value = match length {
            Length::Xmm => Halves { low: mxcsr.binary(Binary::Float(op, lanes), Operands { a: a.low, b: b.low }).map_err(simd_error)?, high: 0 },
            Length::Ymm => {
                let (low, high) = mxcsr.float_halves(op, lanes, Operands { a: a.low, b: b.low }, Operands { a: a.high, b: b.high }).map_err(simd_error)?;
                Halves { low, high }
            }
        };
        Ok(self.set_ymm(dst, length, value))
    }

    /// 二つの半分のそれぞれに、読むオペランドだけから作る演算を当てる。
    pub(super) fn shuffle(&mut self, op: Binary, length: Length, dst: XmmReg, src: Xmm) -> Result<Done, Exit> {
        let b = self.ymm(src, length, false)?;
        let mxcsr = &mut self.vector.of(self.old).mxcsr;
        let low = mxcsr.binary(op, Operands { a: 0, b: b.low }).map_err(simd_error)?;
        let high = mxcsr.binary(op, Operands { a: 0, b: b.high }).map_err(simd_error)?;
        Ok(self.set_ymm(dst, length, Halves { low, high }))
    }

    pub(super) fn shift_immediate(&mut self, op: Binary, length: Length, dst: XmmReg, src: XmmReg, count: u8) -> Result<Done, Exit> {
        let a = self.register(src, length);
        let mxcsr = &mut self.vector.of(self.old).mxcsr;
        let b = u128::from(count);
        let low = mxcsr.binary(op, Operands { a: a.low, b }).map_err(simd_error)?;
        let high = mxcsr.binary(op, Operands { a: a.high, b }).map_err(simd_error)?;
        Ok(self.set_ymm(dst, length, Halves { low, high }))
    }

    pub(super) fn shift_bytes_halves(&mut self, left: bool, length: Length, dst: XmmReg, src: XmmReg, count: u8) -> Done {
        let a = self.register(src, length);
        let value = Halves { low: shift_bytes(left, a.low, count), high: shift_bytes(left, a.high, count) };
        self.set_ymm(dst, length, value)
    }

    pub(super) fn vector_from_int(&mut self, width: Width, dst: XmmReg, src: Place) -> Result<Done, Exit> {
        let value = u128::from(self.read(width, src)?);
        Ok(self.set_ymm(dst, Length::Xmm, Halves { low: value, high: 0 }))
    }

    pub(super) fn vector_to_int(&mut self, width: Width, dst: Place, src: XmmReg) -> Result<Done, Exit> {
        let value = lane(self.old.xmm(src), Lane::Q, 0);
        self.put(width, dst, value)
    }

    pub(super) fn move_quad(&mut self, way: Way, reg: XmmReg, other: Xmm) -> Result<Done, Exit> {
        let quad = |value: u128| Halves { low: u128::from(lane(value, Lane::Q, 0)), high: 0 };
        match (way, other) {
            (Way::Load, _) => {
                let value = self.xmm(other, 8, Alignment::Any)?;
                Ok(self.set_ymm(reg, Length::Xmm, quad(value)))
            }
            (Way::Store, Xmm::Reg(dst)) => Ok(self.set_ymm(dst, Length::Xmm, quad(self.old.xmm(reg)))),
            (Way::Store, Xmm::Mem(mem)) => self.put(Width::W64, Place::Mem(mem), lane(self.old.xmm(reg), Lane::Q, 0)),
        }
    }

    pub(super) fn move_scalar_memory(&mut self, size: Size, way: Way, reg: XmmReg, mem: MemRef) -> Result<Done, Exit> {
        let (bytes, bits) = scalar(size);
        match way {
            Way::Load => {
                let value = self.xmm(Xmm::Mem(mem), bytes, Alignment::Any)?;
                Ok(self.set_ymm(reg, Length::Xmm, Halves { low: value, high: 0 }))
            }
            Way::Store => {
                let width = if bits == Lane::Q { Width::W64 } else { Width::W32 };
                self.put(width, Place::Mem(mem), lane(self.old.xmm(reg), bits, 0))
            }
        }
    }

    pub(super) fn merge_scalar(&mut self, size: Size, dst: XmmReg, first: XmmReg, low: XmmReg) -> Done {
        let (_, bits) = scalar(size);
        let value = with_lane(self.old.xmm(first), bits, 0, lane(self.old.xmm(low), bits, 0));
        self.set_ymm(dst, Length::Xmm, Halves { low: value, high: 0 })
    }

    pub(super) fn mask_halves(&mut self, lane: Lane, length: Length, dst: Reg, src: XmmReg) -> Done {
        let value = self.register(src, length);
        let low = u64::from(move_mask(lane, value.low));
        let high = match length {
            Length::Xmm => 0,
            // 上の半分の印は、下の半分の欄の数だけ上へ置く。
            Length::Ymm => u64::from(move_mask(lane, value.high)) << count(lane),
        };
        self.set_whole(dst, low | high)
    }
}
