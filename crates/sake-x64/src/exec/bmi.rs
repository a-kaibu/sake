//! BMI1・BMI2・LZCNT・POPCNT・CRC32 の実行。

use sake_cpu::alu::low32;
use sake_isa::{Addr64, Bus, Operands};

use super::{Ctx, Done, Exit};
use crate::alu::{self, bmi};
use crate::inst::{Bmi, Place};
use crate::state::{Reg, RegRef, Width};

impl<B: Bus<Addr64>> Ctx<'_, B> {
    /// `src` を読み、`op` の結果を `dst` に書く。
    pub(super) fn bits(&mut self, op: Bmi, width: Width, dst: Reg, src: Place) -> Result<Done, Exit> {
        let value = self.read(width, src)?;
        let low = |reg| RegRef::Low(reg);
        let other = |ctx: &Self, reg| ctx.old.part(width, low(reg));
        let (result, update) = match op {
            Bmi::Popcnt => {
                let (count, update) = alu::population(width, value);
                (count, Some(update))
            }
            Bmi::Tzcnt => some(bmi::zeros(false, width, value)),
            Bmi::Lzcnt => some(bmi::zeros(true, width, value)),
            Bmi::Andn { first } => some(bmi::and_not(width, Operands { a: other(self, first), b: value })),
            Bmi::Blsr => some(bmi::reset_lowest(width, value)),
            Bmi::Blsmsk => some(bmi::mask_through_lowest(width, value)),
            Bmi::Blsi => some(bmi::isolate_lowest(width, value)),
            Bmi::Bzhi { index } => some(bmi::zero_high(width, Operands { a: value, b: other(self, index) })),
            Bmi::Bextr { control } => some(bmi::extract(width, Operands { a: value, b: other(self, control) })),
            Bmi::Pdep { value: source } => (bmi::deposit(width, Operands { a: other(self, source), b: value }), None),
            Bmi::Pext { value: source } => (bmi::gather(width, Operands { a: other(self, source), b: value }), None),
            Bmi::Shlx { count } => (bmi::shift_left(width, Operands { a: value, b: other(self, count) }), None),
            Bmi::Shrx { count } => (bmi::shift_right(width, Operands { a: value, b: other(self, count) }), None),
            Bmi::Sarx { count } => (bmi::shift_arithmetic(width, Operands { a: value, b: other(self, count) }), None),
            Bmi::Rorx { count } => (bmi::rotate_right(width, value, count), None),
            // CRC32 の結果は、読む幅に依らず 32 ビット。
            Bmi::Crc32 => {
                let crc = bmi::crc32c(width, low32(self.old.reg(dst)), value);
                return self.put(Width::W32, Place::Reg(low(dst)), u64::from(crc));
            }
            Bmi::Mulx { low: second } => {
                let (high, bottom) = bmi::multiply(width, Operands { a: other(self, Reg::Rdx), b: value });
                // 同じレジスタなら、後に書く上が残る。
                self.next.set_part(width, low(second), bottom);
                (high, None)
            }
        };
        if let Some(update) = update {
            self.flags(update);
        }
        self.put(width, Place::Reg(low(dst)), result)
    }
}

/// フラグを変える命令の結果。
const fn some((result, update): (u64, sake_cpu::alu::Update)) -> (u64, Option<sake_cpu::alu::Update>) {
    (result, Some(update))
}
