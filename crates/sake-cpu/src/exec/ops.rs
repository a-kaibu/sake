//! ビット検査と文字列の命令。

use crate::alu;
use crate::inst::{BitIndex, BitOp, MemRef, Place, Rep, Seg, StrOp};
use crate::state::{Flags, Reg, Width};

use super::{Bus, Ctx, Done, Exit, Store, accumulator, segment_base};

impl<B: Bus> Ctx<'_, B> {

    pub(super) fn bit(&mut self, op: BitOp, width: Width, base: Place, index: BitIndex) -> Result<Done, Exit> {
        let bits = width.bits();
        let (bit, base) = match (index, base) {
            (BitIndex::Imm(imm), base) => (u32::from(imm) % bits, base),
            (BitIndex::Reg(reg), Place::Reg(_)) => (self.old.part(reg) % bits, base),
            // メモリが相手なら、符号つきのビット番号が指す語まで進む。
            (BitIndex::Reg(reg), Place::Mem(mem)) => {
                let index = width.sign_extend(self.old.part(reg));
                let words = index.cast_signed() >> bits.trailing_zeros();
                let step = words.wrapping_mul(width.bytes().cast_signed()).cast_unsigned();
                (index % bits, Place::Mem(MemRef { disp: mem.disp.wrapping_add(step), ..mem }))
            }
        };
        let value = self.read(width, base)?;
        let mask = 1u32 << bit;
        self.flags(alu::bit_test(value & mask != 0));
        Ok(match op {
            BitOp::Test => Done::NOTHING,
            BitOp::Set => Done::store(self.write(width, base, value | mask)),
            BitOp::Reset => Done::store(self.write(width, base, value & !mask)),
            BitOp::Complement => Done::store(self.write(width, base, value ^ mask)),
        })
    }

    /// 文字列命令の一回ぶん。繰り返しが残っていれば EIP を命令の先頭へ戻す。
    pub(super) fn string(&mut self, op: StrOp, width: Width, rep: Rep, seg: Seg) -> Result<Done, Exit> {
        let repeated = rep != Rep::None;
        if repeated && self.old.reg(Reg::Ecx) == 0 {
            return Ok(Done::NOTHING);
        }
        let step = if self.old.flags.any(Flags::DF) { width.bytes().wrapping_neg() } else { width.bytes() };
        let (esi, edi) = (self.old.reg(Reg::Esi), self.old.reg(Reg::Edi));
        let source = segment_base(self.old, seg).wrapping_add(esi);
        let acc = accumulator(width);
        let (uses_esi, uses_edi) = match op {
            StrOp::Movs | StrOp::Cmps => (true, true),
            StrOp::Stos | StrOp::Scas => (false, true),
            StrOp::Lods => (true, false),
        };
        let store = match op {
            StrOp::Movs => Some(Store::value(edi, width, self.load(width, source)?)),
            StrOp::Stos => Some(Store::value(edi, width, self.old.part(acc))),
            StrOp::Lods => {
                let value = self.load(width, source)?;
                self.next.set_part(acc, value);
                None
            }
            StrOp::Cmps => {
                let a = self.load(width, source)?;
                let b = self.load(width, edi)?;
                self.flags(alu::sub(width, a, b, false).1);
                None
            }
            StrOp::Scas => {
                let b = self.load(width, edi)?;
                self.flags(alu::sub(width, self.old.part(acc), b, false).1);
                None
            }
        };
        if uses_esi {
            self.next.set_reg(Reg::Esi, esi.wrapping_add(step));
        }
        if uses_edi {
            self.next.set_reg(Reg::Edi, edi.wrapping_add(step));
        }
        if repeated {
            let ecx = self.old.reg(Reg::Ecx).wrapping_sub(1);
            self.next.set_reg(Reg::Ecx, ecx);
            let zero = self.next.flags.any(Flags::ZF);
            let matches = match (op, rep) {
                (StrOp::Cmps | StrOp::Scas, Rep::Rep) => zero,
                (StrOp::Cmps | StrOp::Scas, Rep::Repne) => !zero,
                (StrOp::Cmps | StrOp::Scas, Rep::None) | (StrOp::Movs | StrOp::Stos | StrOp::Lods, _) => true,
            };
            if ecx != 0 && matches {
                self.next.eip = self.old.eip;
            }
        }
        Ok(Done::store(store))
    }
}
