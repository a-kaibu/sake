//! 64 ビットの x86 の、値とフラグを計算する命令の持ち上げ。

use sake_cpu::Flags;
use sake_cpu::alu::Shift;
use sake_x64::inst::{AddrSize, Alu, BitIndex, BitOp, Count, MemRef, MulDiv, Place, Value as Operand};
use sake_x64::{Reg, RegRef, Width};

use crate::build::Shift3;
use crate::ir::{Bin, Value};

use super::Effect;
use super::exec::{ACC, AH, DATA, Exec};

impl Exec<'_> {
    /// `unless` が 0 なら命令の後のレジスタの部分を `value` にし、0 でなければレジスタの全てのビットを変えない。
    ///
    /// # 契約
    /// - 後: 上の通り
    /// - 変える: self.b, self.next
    fn set_part_unless(&mut self, unless: Value, width: Width, reg: RegRef, value: Value) {
        let owner = match reg {
            RegRef::Low(reg) => reg,
            RegRef::High(high) => high.owner(),
        };
        let kept = self.next.get(owner);
        self.set_part(width, reg, value);
        let written = self.next.get(owner);
        let chosen = self.b.select(unless, kept, written);
        self.next.set(owner, chosen);
    }

    /// ADD・OR・ADC・SBB・AND・SUB・XOR・CMP。
    ///
    /// # 契約
    /// - 後: 参照実行器の Op::Alu と同じ結果とフラグ
    /// - 変える: self
    pub(super) fn alu(&mut self, op: Alu, width: Width, dst: Place, src: Operand) {
        let a = self.read(width, dst);
        let b = self.operand(width, src);
        let result = self.flags.alu(self.b, op, width, a, b);
        if op != Alu::Cmp {
            self.write(width, dst, result);
        }
    }

    /// 切り詰める掛け算 (IMUL のオペランドが二つか三つの形)。
    ///
    /// # 契約
    /// - 後: 参照実行器の Op::Imul と同じ結果とフラグ
    /// - 変える: self
    ///
    /// 篩型で絞らない: 即値はどの値でも
    #[flux_rs::spec(fn(&mut Self, Width, Reg, Place, Option<u64>))]
    pub(super) fn imul(&mut self, width: Width, dst: Reg, a: Place, b: Option<u64>) {
        let a = self.read(width, a);
        let b = match b {
            Some(k) => self.b.c(k & width.mask()),
            None => self.part(width, RegRef::Low(dst)),
        };
        let (low, flags) = self.b.imul(width, a, b);
        self.flags.set(self.b, Flags::STATUS, flags);
        self.set_part(width, RegRef::Low(dst), low);
    }

    /// BSF・BSR。
    ///
    /// # 契約
    /// - 後: 参照実行器の Op::BitScan と同じ結果とフラグ。元が 0 なら宛先を (32 ビットの形でも上のビットも) 変えない
    /// - 変える: self
    pub(super) fn bit_scan(&mut self, reverse: bool, width: Width, dst: Reg, src: Place) {
        let a = self.read(width, src);
        let (found, zero, flags) = self.b.bit_scan(reverse, width, a);
        self.flags.set(self.b, Flags::STATUS, flags);
        self.set_part_unless(zero, width, RegRef::Low(dst), found);
    }

    /// XADD。
    ///
    /// # 契約
    /// - 後: 参照実行器の Op::Xadd と同じ (源のレジスタを置いてから宛先を書く)
    /// - 変える: self
    pub(super) fn xadd(&mut self, width: Width, dst: Place, src: RegRef) {
        let a = self.read(width, dst);
        let b = self.part(width, src);
        let sum = self.flags.add(self.b, width, a, b);
        self.set_part(width, src, a);
        self.write(width, dst, sum);
    }

    /// MUL・IMUL・DIV・IDIV の一つのオペランドの形。
    ///
    /// # 契約
    /// - 後: 参照実行器の mul_div と同じ結果とフラグ。割り算の例外になる入力では命令は完了しない
    /// - 変える: self
    pub(super) fn mul_div(&mut self, op: MulDiv, width: Width, src: Place) {
        let value = self.read(width, src);
        let high = if width == Width::W8 { AH } else { DATA };
        let a = self.part(width, ACC);
        let (low_result, high_result, flags) = match op {
            MulDiv::Mul | MulDiv::Imul => self.b.widening(op == MulDiv::Imul, width, a, value),
            MulDiv::Div | MulDiv::Idiv => {
                let d = self.part(width, high);
                let divided = self.b.divide(op == MulDiv::Idiv, width, a, d, value);
                let when = self.b.bin(Bin::Or, divided.zero, divided.over);
                self.b.effect(Effect::Leave { when });
                // 状態フラグは全て未定義で、参照実行器は 0 にする。
                (divided.quotient, divided.remainder, self.b.c(0))
            }
        };
        self.flags.set(self.b, Flags::STATUS, flags);
        self.set_part(width, ACC, low_result);
        self.set_part(width, high, high_result);
    }

    /// シフトと回転の回数。
    ///
    /// # 契約
    /// - 後: 幅が 64 なら下の 6 ビット、他は下の 5 ビット
    /// - 変える: self.b
    fn count(&mut self, width: Width, count: Count) -> Value {
        let most = if width == Width::W64 { 63 } else { 31 };
        match count {
            Count::Imm(imm) => self.b.c(u64::from(imm) & most),
            Count::Cl => self.b.bin_c(Bin::And, self.old.get(Reg::Rcx), most),
        }
    }

    /// シフトと、CF を通らない回転。
    ///
    /// # 契約
    /// - 後: 参照実行器の Op::Shift と同じ結果とフラグで真。持ち上げない RCL・RCR なら何もせず偽
    /// - 変える: self
    pub(super) fn shift_or_rotate(&mut self, op: Shift, width: Width, dst: Place, count: Count) -> bool {
        match op {
            Shift::Shl => self.shift(Shift3::Shl, width, dst, count),
            Shift::Shr => self.shift(Shift3::Shr, width, dst, count),
            Shift::Sar => self.shift(Shift3::Sar, width, dst, count),
            Shift::Rol => self.rotate(true, width, dst, count),
            Shift::Ror => self.rotate(false, width, dst, count),
            Shift::Rcl | Shift::Rcr => return false,
        }
        true
    }

    /// SHL・SHR・SAR。
    ///
    /// # 契約
    /// - 後: 参照実行器の alu::shift と同じ結果とフラグ (回数が 0 ならフラグは変わらない)
    /// - 変える: self
    fn shift(&mut self, op: Shift3, width: Width, dst: Place, count: Count) {
        let a = self.read(width, dst);
        let count = self.count(width, count);
        let (result, flags) = self.b.shift(op, width, a, count);
        self.flags.set_if_counted(self.b, Flags::STATUS, flags, count);
        self.write(width, dst, result);
    }

    /// ROL・ROR。
    ///
    /// # 契約
    /// - 後: 参照実行器の alu::shift と同じ結果と CF・OF (回数が 0 ならフラグは変わらない)
    /// - 変える: self
    fn rotate(&mut self, left: bool, width: Width, dst: Place, count: Count) {
        let a = self.read(width, dst);
        let count = self.count(width, count);
        let (bits, mask) = (u64::from(width.bits()), width.mask());
        // 回数を幅で割った余りだけ回す。余りが 0 なら、反対向きのシフトは全てを押し出す (幅が 64 なら動かさない) ので、
        // 二つの和は元の値のままになる。
        let by = self.b.bin_c(Bin::And, count, bits.wrapping_sub(1));
        let bits = self.b.c(bits);
        let back = self.b.bin(Bin::Sub, bits, by);
        let (up, down) = if left { (by, back) } else { (back, by) };
        let up = self.b.bin(Bin::Shl, a, up);
        let down = self.b.bin(Bin::Shr, a, down);
        let turned = self.b.bin(Bin::Or, up, down);
        let result = self.b.bin_c(Bin::And, turned, mask);
        let top = self.b.msb(width, result);
        // 左なら最下位へ、右なら最上位へ入ったビットが CF。OF は左なら最上位と CF、右なら上の二つのビットの排他的和。
        let (carry, other) = if left {
            let low = self.b.bit(result, 0);
            (low, low)
        } else {
            (top, self.b.bit(result, width.bits().saturating_sub(2)))
        };
        let overflow = self.b.bin(Bin::Xor, top, other);
        let flags = self.b.compose(&[(carry, Flags::CF), (overflow, Flags::OF)]);
        self.flags.set_if_counted(self.b, Flags::CF | Flags::OF, flags, count);
        self.write(width, dst, result);
    }

    /// SHLD・SHRD (32・64 ビット)。
    ///
    /// # 契約
    /// - 後: 参照実行器の alu::double_shift と同じ結果とフラグ (回数が 0 なら何も変わらない)
    /// - 変える: self
    pub(super) fn double_shift(&mut self, left: bool, width: Width, dst: Place, src: Reg, count: Count) {
        let a = self.read(width, dst);
        let b = self.part(width, RegRef::Low(src));
        let count = self.count(width, count);
        let inside = u64::from(width.bits().wrapping_sub(1));
        // 空いた所へ入る値は、反対向きに「幅 - 回数」だけ動かした b。1 と「幅 - 1 - 回数」に分けると、回数が 0 のとき 0 になる。
        let rest = self.b.bin_c(Bin::Xor, count, inside);
        let (kept, filled, out) = if left {
            let half = self.b.bin_c(Bin::Shr, b, 1);
            let over = self.b.bin_c(Bin::Shr, a, 1);
            (self.b.bin(Bin::Shl, a, count), self.b.bin(Bin::Shr, half, rest), self.b.bin(Bin::Shr, over, rest))
        } else {
            let last = self.b.bin_c(Bin::Sub, count, 1);
            let twice = self.b.bin_c(Bin::Shl, b, 1);
            (self.b.bin(Bin::Shr, a, count), self.b.bin(Bin::Shl, twice, rest), self.b.bin(Bin::Shr, a, last))
        };
        let joined = self.b.bin(Bin::Or, kept, filled);
        let result = self.b.bin_c(Bin::And, joined, width.mask());
        let carry = self.b.bit(out, 0);
        let changed = self.b.bin(Bin::Xor, a, result);
        let overflow = self.b.msb(width, changed);
        let [sf, zf, pf] = self.b.szp(width, result);
        let flags = self.b.compose(&[(carry, Flags::CF), pf, zf, sf, (overflow, Flags::OF)]);
        self.flags.set_if_counted(self.b, Flags::STATUS, flags, count);
        self.write(width, dst, result);
    }

    /// BT・BTS・BTR・BTC。
    ///
    /// # 契約
    /// - 後: 参照実行器の bit と同じ結果と CF (他の状態フラグは参照実行器の bit_test と同じく変えない)
    /// - 変える: self
    pub(super) fn bit(&mut self, op: BitOp, width: Width, base: Place, index: BitIndex) {
        let inside = u64::from(width.bits().wrapping_sub(1));
        let index = match index {
            BitIndex::Imm(imm) => self.b.c(u64::from(imm) & inside),
            BitIndex::Reg(reg) => {
                let index = self.part(width, reg);
                self.b.sign_extend(width, index)
            }
        };
        let at = self.b.bin_c(Bin::And, index, inside);
        let addr = match base {
            Place::Reg(_) => None,
            Place::Mem(mem) => {
                // 番号のうち幅の中のビットを除いた分を、バイトに直して足す。番地の幅に切るのは足した後。
                let beyond = self.b.bin_c(Bin::And, index, !inside);
                let step = self.b.bin_c(Bin::Sar, beyond, 3);
                let offset = self.offset(self.old, MemRef { addr: AddrSize::A64, ..mem });
                let offset = self.b.bin(Bin::Add, offset, step);
                let offset = self.wrap(offset, mem.addr);
                Some(self.linear(mem.seg, offset))
            }
        };
        let value = match (base, addr) {
            (_, Some(addr)) => self.load(width, addr),
            (place, None) => self.read(width, place),
        };
        let down = self.b.bin(Bin::Shr, value, at);
        let carry = self.b.bin_c(Bin::And, down, 1);
        self.flags.set(self.b, Flags::STATUS & !Flags::ZF, carry);
        let one = self.b.c(1);
        let mask = self.b.bin(Bin::Shl, one, at);
        let result = match op {
            BitOp::Test => return,
            BitOp::Set => self.b.bin(Bin::Or, value, mask),
            BitOp::Complement => self.b.bin(Bin::Xor, value, mask),
            BitOp::Reset => {
                let others = self.b.bin_c(Bin::Xor, mask, u64::MAX);
                self.b.bin(Bin::And, value, others)
            }
        };
        match addr {
            Some(addr) => self.store = Some(Effect::Store { width, addr, value: result }),
            None => self.write(width, base, result),
        }
    }

    /// BSWAP (32・64 ビット)。
    ///
    /// # 契約
    /// - 後: 参照実行器の Op::Bswap と同じ結果
    /// - 変える: self.b, self.next
    pub(super) fn bswap(&mut self, width: Width, reg: Reg) {
        let mut x = self.old.get(reg);
        // 隣り合うバイト、16 ビット、32 ビットの順に入れ替える。
        for (by, low) in [(8, 0x00FF_00FF_00FF_00FF), (16, 0x0000_FFFF_0000_FFFF)] {
            let down = self.b.bin_c(Bin::Shr, x, by);
            let down = self.b.bin_c(Bin::And, down, low);
            let up = self.b.bin_c(Bin::And, x, low);
            let up = self.b.bin_c(Bin::Shl, up, by);
            x = self.b.bin(Bin::Or, down, up);
        }
        if width == Width::W64 {
            let down = self.b.bin_c(Bin::Shr, x, 32);
            let up = self.b.bin_c(Bin::Shl, x, 32);
            x = self.b.bin(Bin::Or, down, up);
        }
        self.set_part(width, RegRef::Low(reg), x);
    }

    /// CMPXCHG。
    ///
    /// # 契約
    /// - 後: 参照実行器の Op::Cmpxchg と同じ。違うときのレジスタの宛先は上のビットも変えない
    /// - 変える: self
    pub(super) fn cmpxchg(&mut self, width: Width, dst: Place, src: RegRef) {
        let expected = self.part(width, ACC);
        let found = self.read(width, dst);
        self.flags.compare(self.b, width, expected, found);
        let equal = self.b.bin(Bin::Eq, expected, found);
        let replacement = self.part(width, src);
        self.set_part_unless(equal, width, ACC, found);
        match dst {
            Place::Mem(_) => {
                let written = self.b.select(equal, replacement, found);
                self.write(width, dst, written);
            }
            Place::Reg(reg) => {
                let different = self.b.not1(equal);
                self.set_part_unless(different, width, reg, replacement);
            }
        }
    }
}
