//! ビット検査と文字列の命令。

use sake_isa::Operands;
use crate::alu;
use crate::inst::{AddrSize, BitIndex, BitOp, MemRef, Place, Rep, Seg, StrOp};
use crate::state::{Flags, Reg, RegRef, Width};

use super::{Bus, Ctx, Done, Exit, Store, segment_base};

impl<B: Bus> Ctx<'_, B> {

    /// ビット検査 (BT・BTS・BTR・BTC): CF に選んだビットを入れ、書き換える形なら書き換えた値の書き込みを返す。メモリが相手でレジスタのビット番号なら、符号つきの番号が指す語を読む。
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
    pub(super) fn string(&mut self, op: StrOp, width: Width, rep: Rep, seg: Seg, addr: AddrSize) -> Result<Done, Exit> {
        let repeated = rep != Rep::None;
        let (si, di, cx) = (addr.reg(Reg::Esi), addr.reg(Reg::Edi), addr.reg(Reg::Ecx));
        if repeated && self.old.part(cx) == 0 {
            return Ok(Done::NOTHING);
        }
        let step = if self.old.flags.any(Flags::DF) { width.bytes().wrapping_neg() } else { width.bytes() };
        let (esi, edi) = (self.old.part(si), self.old.part(di));
        let source = segment_base(self.old, seg).wrapping_add(esi);
        let acc = RegRef::accumulator(width);
        let (uses_esi, uses_edi) = op.pointers();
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
                self.flags(alu::sub(width, Operands { a, b }, false).1);
                None
            }
            StrOp::Scas => {
                let b = self.load(width, edi)?;
                self.flags(alu::sub(width, Operands { a: self.old.part(acc), b }, false).1);
                None
            }
        };
        // set_part は部分の幅へ切り詰めるので、16 ビットの番地の SI・DI・CX は 2^16 で回り、上位の 16 ビットは残る。
        if uses_esi {
            self.next.set_part(si, esi.wrapping_add(step));
        }
        if uses_edi {
            self.next.set_part(di, edi.wrapping_add(step));
        }
        if repeated {
            let count = self.old.part(cx).wrapping_sub(1) & addr.mask();
            self.next.set_part(cx, count);
            let zero = self.next.flags.any(Flags::ZF);
            let matches = op.repeat_while(rep).is_none_or(|want| zero == want);
            if count != 0 && matches {
                self.next.eip = self.old.eip;
            }
        }
        Ok(Done::store(store))
    }
}
