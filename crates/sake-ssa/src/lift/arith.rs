//! 演算の命令: 二項と単項の演算、交換、シフト、回転。

use sake_cpu::inst::{Alu, Count, MemRef, Place, Unary, Value as Operand};
use sake_cpu::{Flags, Reg, RegRef, Width};
use crate::build::Shift3;
use crate::ir::{Bin, Chunk, Effect, Value};
use super::{Exec};

impl Exec<'_> {
    /// # 契約
    /// - 後: 参照実行器と同じ二項演算 `op`: STATUS のフラグを入れ、CMP 以外は結果を `dst` へ書く @test(lifted_blocks_and_their_rewrites_match_the_reference)
    pub(super) fn alu(&mut self, op: Alu, width: Width, dst: Place, src: Operand) {
        let a = self.read(width, dst);
        let b = self.operand(width, src);
        let result = self.flags.alu(self.b, op, width, a, b);
        match op {
            Alu::Cmp => {}
            Alu::Add | Alu::Or | Alu::Adc | Alu::Sbb | Alu::And | Alu::Sub | Alu::Xor => self.write(width, dst, result),
        }
    }

    /// XADD: 足した値を宛先へ書き、宛先の前の値を源のレジスタへ置く (源と宛先が同じレジスタなら和が残る)。
    ///
    /// # 契約
    /// - 後: 参照実行器と同じ XADD (フラグは ADD と同じ、源のレジスタを置いてから宛先を書く) @test(lifted_blocks_and_their_rewrites_match_the_reference)
    pub(super) fn xadd(&mut self, width: Width, dst: Place, src: RegRef) {
        let a = self.read(width, dst);
        let b = self.old_part(src);
        let sum = self.flags.add(self.b, width, a, b);
        self.set_part(src, a);
        self.write(width, dst, sum);
    }

    /// CMPXCHG: 累算器と宛先を比べ (フラグは CMP と同じ)、等しければ源を、違えば宛先の値をそのまま宛先へ書き
    /// (メモリなら必ず書く)、累算器を宛先の前の値にする。等しいときは累算器と前の値が同じなので、累算器へは
    /// どちらでも前の値を置けばよい。
    ///
    /// # 契約
    /// - 後: 参照実行器と同じ CMPXCHG (宛先へは必ず書く) @test(lifted_blocks_and_their_rewrites_match_the_reference)
    pub(super) fn cmpxchg(&mut self, width: Width, dst: Place, src: RegRef) {
        let acc = RegRef::accumulator(width);
        let expected = self.old_part(acc);
        let found = self.read(width, dst);
        self.flags.compare(self.b, width, expected, found);
        let equal = self.b.bin(Bin::Eq, expected, found);
        let replacement = self.old_part(src);
        let written = self.b.select(equal, replacement, found);
        self.set_part(acc, found);
        self.write(width, dst, written);
    }

    /// CMPXCHG8B: EDX:EAX と 64 ビットの宛先を比べ、等しければ ECX:EBX を、違えば宛先の値をそのまま宛先へ書き
    /// (必ず書く)、EDX:EAX を宛先の前の値にする (等しいときは同じ値)。変えるフラグは ZF だけ。
    ///
    /// # 契約
    /// - 後: 参照実行器と同じ CMPXCHG8B (宛先へは必ず書く) @test(cmpxchg8b_blocks_match_the_reference)
    pub(super) fn cmpxchg8b(&mut self, mem: MemRef) {
        let addr = self.address(self.old, mem);
        let [low, high] = self.quad(addr);
        let [eax, edx, ebx, ecx] = [Reg::Eax, Reg::Edx, Reg::Ebx, Reg::Ecx].map(|reg| self.old_part(RegRef::full(reg)));
        let low_equal = self.b.bin(Bin::Eq, low, eax);
        let high_equal = self.b.bin(Bin::Eq, high, edx);
        let equal = self.b.bin(Bin::And, low_equal, high_equal);
        let written = [self.b.select(equal, ebx, low), self.b.select(equal, ecx, high)];
        let zero_flag = self.b.bin_c(Bin::Shl, equal, Flags::ZF.trailing_zeros());
        self.flags.set(self.b, Flags::ZF, zero_flag);
        self.set_part(RegRef::full(Reg::Eax), low);
        self.set_part(RegRef::full(Reg::Edx), high);
        self.store = Some(Effect::StoreWide { addr, chunk: Chunk::Eight(written) });
    }

    /// # 契約
    /// - 後: 参照実行器と同じ単項演算 `op` (INC・DEC は CF を変えない、NOT はフラグを変えない) @test(lifted_blocks_and_their_rewrites_match_the_reference)
    pub(super) fn unary(&mut self, op: Unary, width: Width, dst: Place) {
        let a = self.read(width, dst);
        let result = self.flags.unary(self.b, op, width, a);
        self.write(width, dst, result);
    }

    /// # 契約
    /// - 後: 参照実行器と同じ SHL・SHR・SAR。回数は 32 で割った余りで、0 ならフラグを変えない @test(lifted_blocks_and_their_rewrites_match_the_reference)
    pub(super) fn shift(&mut self, op: Shift3, width: Width, dst: Place, count: Count) {
        let a = self.read(width, dst);
        let a = self.b.bin_c(Bin::And, a, width.mask());
        let result = match count {
            Count::Imm(imm) => {
                let count = u32::from(imm) % 32;
                if count == 0 {
                    a
                } else {
                    let count = self.b.c(count);
                    // 回数が 0 でない定数ならフラグは遅延できる (0 ならフラグを変えないので遅延の形にできない)。
                    self.flags.shift_lazy(self.b, op, width, a, count)
                }
            }
            Count::Cl => {
                let count = self.b.bin_c(Bin::And, self.old.get(Reg::Ecx), 31);
                let (result, flags) = self.b.shift(op, width, a, count);
                self.flags.set_if_counted(self.b, Flags::STATUS, flags, count);
                result
            }
        };
        self.write(width, dst, result);
    }

    /// シフトと回転の回数 (即値か CL を 32 で割った余り)。
    fn turns(&mut self, count: Count) -> Value {
        match count {
            Count::Imm(imm) => self.b.c(u32::from(imm) % 32),
            Count::Cl => self.b.bin_c(Bin::And, self.old.get(Reg::Ecx), 31),
        }
    }

    /// # 契約
    /// - 後: 参照実行器と同じ 32 ビットの SHLD・SHRD。回数は 32 で割った余りで、0 ならフラグを変えない @test(lifted_double_shifts_match_the_reference_for_every_count)
    pub(super) fn double_shift(&mut self, left: bool, dst: Place, src: RegRef, count: Count) {
        let a = self.read(Width::W32, dst);
        let b = self.old_part(src);
        let count = self.turns(count);
        let (result, flags) = self.b.double_shift(left, Width::W32, a, b, count);
        self.flags.set_if_counted(self.b, Flags::STATUS, flags, count);
        self.write(Width::W32, dst, result);
    }

    /// # 契約
    /// - 後: 参照実行器と同じ ROL・ROR。回数は 32 で割った余りで、0 ならフラグを変えない。フラグは CF と OF だけを変える @test(lifted_blocks_and_their_rewrites_match_the_reference) @test(rotates_match_the_reference_for_every_count)
    pub(super) fn rotate(&mut self, left: bool, width: Width, dst: Place, count: Count) {
        let a = self.read(width, dst);
        let a = self.b.bin_c(Bin::And, a, width.mask());
        let count = self.turns(count);
        let (result, flags) = self.b.rotate(left, width, a, count);
        self.flags.set_if_counted(self.b, Flags::CF | Flags::OF, flags, count);
        self.write(width, dst, result);
    }
}
