//! SSE・SSE2 のうち、浮動小数点の値を汎用レジスタ・フラグと行き来させるもの。

use sake_isa::{Operands, Fraction, Alignment};
use crate::ieee::Size;
use crate::inst::sse::Xmm;
use crate::inst::Place;
use crate::state::{RegBits, RegRef, Width};

use crate::sse::lanes::{lane, width};
use crate::exec::{Bus, Ctx, Done, Exit};

impl<B: Bus> Ctx<'_, B> {
    /// COMISS・UCOMISS・COMISD・UCOMISD: 比べた順を ZF・PF・CF にする (OF・SF・AF は 0)。
    pub(super) fn simd_compare_flags(&mut self, size: Size, quiet_nan_raises: bool, a: RegBits, b: Xmm) -> Result<Done, Exit> {
        let b = self.xmm(b, width(size).0, Alignment::Any)?;
        let a = self.old.sse.reg(a);
        let sse = self.simd();
        let update = sse.mxcsr.compare_flags(size, quiet_nan_raises, Operands { a, b }).map_err(super::simd_error)?;
        self.flags(update);
        Ok(Done::NOTHING)
    }

    /// CVTSI2SS・CVTSI2SD: 32 ビットの符号付き整数を下の欄へ変換する。
    pub(super) fn convert_from_int(&mut self, size: Size, dst: RegBits, src: Place) -> Result<Done, Exit> {
        let value = self.read(Width::W32, src)?;
        self.simd().from_int(size, dst, value).map_err(super::simd_error)?;
        Ok(Done::NOTHING)
    }

    /// CVTSS2SI・CVTTSS2SI・CVTSD2SI・CVTTSD2SI: 下の欄を 32 ビットの符号付き整数へ変換する。
    pub(super) fn convert_to_int(&mut self, size: Size, fraction: Fraction, dst: RegRef, src: Xmm) -> Result<Done, Exit> {
        let (bytes, bits) = width(size);
        let value = lane(self.xmm(src, bytes, Alignment::Any)?, bits, 0);
        let result = self.simd().to_int(size, fraction, value).map_err(super::simd_error)?;
        self.next.set_part(dst, result);
        Ok(Done::NOTHING)
    }
}
