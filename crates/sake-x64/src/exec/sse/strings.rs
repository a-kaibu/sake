//! SSE4.2 の文字列の比較の作用。値の計算は sake-cpu の [`sake_cpu::sse::strings`]。

use sake_cpu::alu::low32;
use sake_isa::{Addr64, Alignment, Bus, Operands};

use crate::inst::sse::{Lengths, StringCompare, StringOutput};
use crate::state::{Reg, Width, XmmReg};

use super::super::{Ctx, Done, Exit};

impl<B: Bus<Addr64>> Ctx<'_, B> {
    /// PCMPxSTRx: 番号は RCX (上は 0) へ、覆いは XMM0 へ書き、フラグを決める。
    pub(super) fn compare_strings(&mut self, StringCompare { control, lengths, output, a, b }: StringCompare) -> Result<Done, Exit> {
        let second = self.xmm(b, 16, Alignment::Any)?;
        let first = self.old.xmm(a);
        let strings = match lengths {
            Lengths::Terminated => Operands { a: control.terminated(first), b: control.terminated(second) },
            Lengths::Registers(width) => {
                let count = |reg| {
                    let value = self.old.reg(reg);
                    if width == Width::W64 { value.cast_signed() } else { i64::from(low32(value).cast_signed()) }
                };
                Operands { a: control.counted(first, count(Reg::Rax)), b: control.counted(second, count(Reg::Rdx)) }
            }
        };
        let (result, update) = control.compare(strings);
        self.flags(update);
        match output {
            StringOutput::Index => self.put(Width::W32, crate::inst::Place::Reg(crate::state::RegRef::Low(Reg::Rcx)), u64::from(control.index(result))),
            StringOutput::Mask => Ok(self.set_xmm(XmmReg::from_bits(0), control.mask(result))),
        }
    }
}
