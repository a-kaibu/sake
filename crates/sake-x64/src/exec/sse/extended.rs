//! SSSE3・SSE4.1 の命令の作用。値の計算は sake-cpu の [`sake_cpu::sse::extended`]。

use sake_cpu::ieee::Size;
use sake_cpu::sse::extended::test_bits;
use sake_cpu::sse::lanes::{count, lane, with_lane};
use sake_isa::{Addr64, Bus, Operands, Alignment};
use sake_num::{Absent, OrAbsent as _};

use crate::inst::Place;
use crate::inst::sse::{Choice, Extended, Lane, Lanes, Xmm};
use crate::state::{Width, XmmReg};

use super::super::{Ctx, Done, Exit};
use super::simd_error;

/// 欄と同じ大きさの、汎用の読み書きの幅。
const fn general(width: Lane) -> Width {
    match width {
        Lane::B => Width::W8,
        Lane::W => Width::W16,
        Lane::D => Width::W32,
        Lane::Q => Width::W64,
    }
}

/// 即値が選ぶ欄 (欄の数で割った余り)。
fn selected(width: Lane, index: u8) -> u32 {
    u32::from(index).checked_rem(count(width)).absent(Absent::DividedByZero, 0)
}

impl<B: Bus<Addr64>> Ctx<'_, B> {
    /// 二つの値から一つを作る命令。16 バイトのメモリのオペランドは 16 の倍数の番地。
    #[flux_rs::spec(fn(&mut Self, Extended, XmmReg, Xmm) -> Result<Done, Exit>)]
    pub(super) fn extended(&mut self, op: Extended, dst: XmmReg, src: Xmm) -> Result<Done, Exit> {
        let second = self.xmm(src, op.bytes(), Alignment::of_operand(op.bytes()))?;
        Ok(self.set_xmm(dst, op.apply(Operands { a: self.old.xmm(dst), b: second })))
    }

    /// PBLENDVB・BLENDVPS・BLENDVPD。覆いは XMM0。
    pub(super) fn blend_by_sign(&mut self, choice: Choice, dst: XmmReg, src: Xmm) -> Result<Done, Exit> {
        let second = self.xmm(src, 16, Alignment::Sixteen)?;
        let operands = Operands { a: self.old.xmm(dst), b: second };
        Ok(self.set_xmm(dst, choice.by_sign(operands, self.old.xmm(XmmReg::from_bits(0)))))
    }

    /// PTEST。
    pub(super) fn test_bits(&mut self, a: XmmReg, b: Xmm) -> Result<Done, Exit> {
        let second = self.xmm(b, 16, Alignment::Sixteen)?;
        self.flags(test_bits(Operands { a: self.old.xmm(a), b: second }));
        Ok(Done::NOTHING)
    }

    /// PINSRB・PINSRW・PINSRD・PINSRQ。レジスタは下の欄の大きさ (AH などは読まない)。
    pub(super) fn insert(&mut self, width: Lane, dst: XmmReg, src: Place, index: u8) -> Result<Done, Exit> {
        let value = match src {
            Place::Reg(_) => self.read(Width::W64, src)?,
            Place::Mem(_) => self.read(general(width), src)?,
        };
        Ok(self.set_xmm(dst, with_lane(self.old.xmm(dst), width, selected(width, index), value)))
    }

    /// PEXTRB・PEXTRW・PEXTRD・PEXTRQ・EXTRACTPS。レジスタは 64 ビット全てを書く。
    pub(super) fn extract(&mut self, width: Lane, dst: Place, src: XmmReg, index: u8) -> Result<Done, Exit> {
        let value = lane(self.old.xmm(src), width, selected(width, index));
        match dst {
            Place::Reg(_) => self.put(Width::W64, dst, value),
            Place::Mem(_) => self.put(general(width), dst, value),
        }
    }

    /// ROUNDPS・ROUNDPD・ROUNDSS・ROUNDSD。
    pub(super) fn round(&mut self, lanes: Lanes, control: u8, dst: XmmReg, src: Xmm) -> Result<Done, Exit> {
        let second = self.xmm(src, lanes.bytes(), Alignment::of_operand(lanes.bytes()))?;
        let value = self.vector.of(self.old).mxcsr.round(lanes, Operands { a: self.old.xmm(dst), b: second }, control).map_err(simd_error)?;
        Ok(self.set_xmm(dst, value))
    }

    /// DPPS・DPPD。
    pub(super) fn dot_product(&mut self, size: Size, control: u8, dst: XmmReg, src: Xmm) -> Result<Done, Exit> {
        let second = self.xmm(src, 16, Alignment::Sixteen)?;
        let value = self.vector.of(self.old).mxcsr.dot_product(size, Operands { a: self.old.xmm(dst), b: second }, control).map_err(simd_error)?;
        Ok(self.set_xmm(dst, value))
    }
}
