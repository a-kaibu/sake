//! ビット検査、二つ組の比べて交換、文字列の命令。

use sake_cpu::Flags;
use sake_isa::{Addr64, Bus};

use crate::alu;
use crate::inst::{AddrSize, BitIndex, BitOp, MemRef, Place, Rep, Seg, StrOp, Trap};
use crate::state::{Reg, RegRef, Width, halves};

use super::{Ctx, Done, Exit, Segment, Store, address_of, reach, segment_base};

impl<B: Bus<Addr64>> Ctx<'_, B> {
    /// # 契約
    /// - 拒む: メモリを読めなければ [`Ctx::load_at`] と同じ
    /// - 後: ビット検査 (BT・BTS・BTR・BTC): CF に選んだビットを入れ、書き換える形なら書き換えた値の書き込みを返す。メモリが相手でレジスタの番号なら、符号つきの番号が指す語まで進む
    /// - 変える: self
    /// - 失敗: 変えうる self — 写しの上の途中の変更と、Bus が控えた失敗の理由。step は失敗した命令の写しを捨てる
    pub(super) fn bit(&mut self, op: BitOp, width: Width, base: Place, index: BitIndex) -> Result<Done, Exit> {
        let index = match index {
            BitIndex::Imm(imm) => u64::from(imm) & u64::from(width.bits().wrapping_sub(1)),
            BitIndex::Reg(reg) => width.sign_extend(self.old.part(width, reg)),
        };
        let mask = 1u64.wrapping_shl(sake_cpu::alu::low32(index) & width.bits().wrapping_sub(1));
        let base = match base {
            Place::Reg(_) => base,
            Place::Mem(mem) => {
                // 番号のうち幅の中のビットを除いた分を、バイトに直して足す。即値では 0 になる。
                let step = (index & !u64::from(width.bits().wrapping_sub(1))).cast_signed() >> 3;
                Place::Mem(MemRef { disp: mem.disp.wrapping_add(step.cast_unsigned()), ..mem })
            }
        };
        let value = self.read(width, base)?;
        self.flags(alu::bit_test(value & mask != 0));
        match op {
            BitOp::Test => Ok(Done::NOTHING),
            BitOp::Set => self.put(width, base, value | mask),
            BitOp::Reset => self.put(width, base, value & !mask),
            BitOp::Complement => self.put(width, base, value ^ mask),
        }
    }

    /// CMPXCHG8B・CMPXCHG16B。ZF だけを変える。
    ///
    /// # 契約
    /// - 拒む: 16 バイトの形で番地が 16 の倍数でなければ `Trap(Protection)`、正準でなければ [`address_of`] の例外、読めなければ `Fault`
    /// - 後: メモリが D:A と等しければ ZF を立てて C:B を書き、でなければ ZF を落としてメモリの値を D:A に入れ、同じ値を書き戻す
    /// - 変える: self
    /// - 失敗: 変えうる self.bus — Bus の実装は失敗の理由を控えてよい (写しは読んだ後に変える)
    pub(super) fn exchange_pair(&mut self, half: Width, mem: MemRef) -> Result<Done, Exit> {
        let low = |reg| RegRef::Low(reg);
        let mut bytes = [0; 16];
        let len = if half == Width::W64 { 16 } else { 8u8 };
        let addr = address_of(self.old, self.next.rip, mem, len)?;
        if len == 16 && addr.get() & 15 != 0 {
            return Err(Exit::Trap(Trap::Protection));
        }
        self.load_bytes(addr, bytes.get_mut(..usize::from(len)).unwrap_or_default())?;
        let pair = alu::split(u128::from_le_bytes(bytes));
        let found = if half == Width::W64 {
            (pair.low, pair.high)
        } else {
            let (low, high) = halves(pair.low);
            (u64::from(low), u64::from(high))
        };
        let expected = (self.old.part(half, low(Reg::Rax)), self.old.part(half, low(Reg::Rdx)));
        let equal = found == expected;
        self.next.flags = self.next.flags.with(Flags::ZF, if equal { Flags::ZF } else { 0 });
        let written = if equal {
            (self.old.part(half, low(Reg::Rbx)), self.old.part(half, low(Reg::Rcx)))
        } else {
            self.next.set_part(half, low(Reg::Rax), found.0);
            self.next.set_part(half, low(Reg::Rdx), found.1);
            found
        };
        let joined = u128::from(written.0) | u128::from(written.1).wrapping_shl(half.bits());
        Ok(Done::store(Some(Store { addr, bytes: joined.to_le_bytes(), len: usize::from(len) })))
    }

    /// 文字列命令の一回ぶん。繰り返しが残っていれば RIP を命令の先頭へ戻す。
    ///
    /// # 契約
    /// - 拒む: 番地が正準でなければ `Trap(Protection)`、メモリを読めなければ `Fault`
    /// - 後: 文字列命令の一回ぶん: 値を移す・比べる・積み、RSI・RDI (32 ビットの番地なら ESI・EDI) を DF の向きへ進め、繰り返しが残っていれば RIP を命令の先頭へ、フラグを命令の前へ戻す
    /// - 変える: self
    /// - 失敗: 変えうる self — 写しの上の途中の変更と、Bus が控えた失敗の理由。step は失敗した命令の写しを捨てる
    pub(super) fn string(&mut self, op: StrOp, width: Width, rep: Rep, seg: Seg, addr: AddrSize) -> Result<Done, Exit> {
        let (si, di, cx, reach_width) = (RegRef::Low(Reg::Rsi), RegRef::Low(Reg::Rdi), RegRef::Low(Reg::Rcx), addr.width());
        let repeated = rep != Rep::None;
        let left = self.old.part(reach_width, cx);
        if repeated && left == 0 {
            return Ok(Done::NOTHING);
        }
        let len = width.bytes();
        let (from, to) = (self.old.part(reach_width, si), self.old.part(reach_width, di));
        let source = || reach(segment_base(self.old, seg).wrapping_add(from), len, Segment::Data);
        let target = || reach(to, len, Segment::Data);
        let acc = RegRef::Low(Reg::Rax);
        let store = match op {
            StrOp::Movs => {
                let value = self.load(width, source()?)?;
                Some(Store::value(target()?, width, value))
            }
            StrOp::Stos => Some(Store::value(target()?, width, self.old.part(width, acc))),
            StrOp::Lods => {
                let source = source()?;
                let value = self.load(width, source)?;
                self.next.set_part(width, acc, value);
                None
            }
            StrOp::Cmps => {
                // CPU は RDI の側を先に読む (両方が失敗するとき、報せるのは RDI の側)。
                let b = self.load(width, target()?)?;
                let a = self.load(width, source()?)?;
                self.flags(alu::sub(width, a, b, false).1);
                None
            }
            StrOp::Scas => {
                let target = target()?;
                let b = self.load(width, target)?;
                self.flags(alu::sub(width, self.old.part(width, acc), b, false).1);
                None
            }
        };
        let step = u64::from(width.bytes());
        let step = if self.old.flags.any(Flags::DF) { step.wrapping_neg() } else { step };
        let (uses_si, uses_di) = op.pointers();
        if uses_si {
            self.next.set_part(reach_width, si, from.wrapping_add(step));
        }
        if uses_di {
            self.next.set_part(reach_width, di, to.wrapping_add(step));
        }
        if repeated {
            self.next.set_part(reach_width, cx, left.wrapping_sub(1));
            let zero = self.next.flags.any(Flags::ZF);
            if left != 1 && op.repeat_while(rep).is_none_or(|want| zero == want) {
                self.next.rip = self.old.rip;
                // 比べる命令のフラグは、繰り返しが終わるときにだけ変わる (途中で止まれば命令の前のまま)。
                self.next.flags = self.old.flags;
            }
        }
        Ok(Done::store(store))
    }
}
