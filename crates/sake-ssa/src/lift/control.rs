//! 分岐と、フラグ・累算器・バイトの並びの命令の持ち上げ。

use sake_cpu::alu::DivideError;
use sake_cpu::inst::{AddrSize, FlagOp, LoopKind, MulDiv, Op, Place, Target, Trap};
use sake_cpu::{Flags, Reg, RegRef, Width};

use super::Exec;
use crate::ir::{Bin, Value};

impl Exec<'_> {
    /// フラグ・累算器・バイトの並び・切り詰める掛け算・ビットの走査の命令。持ち上げない命令なら `false`。
    ///
    /// # 契約
    /// - 後: フラグ・累算器・バイトの並び・切り詰める掛け算 (IMUL のオペランド二つ・三つ)・割り算 (DIV・IDIV、#DE の作用つき)・ビットの走査 (BSF・BSR) の命令 `op` を参照実行器と同じ意味で写して `true`。持ち上げない命令なら `false` (呼び出し側が作ったものを戻す) @test(lifted_blocks_and_their_rewrites_match_the_reference)
    /// - 変える: self.b, self.next
    pub(super) fn register_ops(&mut self, op: Op) -> bool {
        match op {
            Op::Lahf => {
                let low = self.b.bin_c(Bin::And, self.old.flags, Flags::LAHF);
                let low = self.b.bin_c(Bin::Or, low, 2);
                self.set_part(RegRef::AH, low);
            }
            Op::Sahf => {
                let ah = self.old_part(RegRef::AH);
                self.next.flags = self.b.with(self.old.flags, Flags::LAHF, ah);
            }
            Op::Flag(op) => {
                let flags = self.old.flags;
                self.next.flags = match op {
                    FlagOp::Clc => self.b.bin_c(Bin::And, flags, !Flags::CF),
                    FlagOp::Stc => self.b.bin_c(Bin::Or, flags, Flags::CF),
                    FlagOp::Cmc => self.b.bin_c(Bin::Xor, flags, Flags::CF),
                    FlagOp::Cld => self.b.bin_c(Bin::And, flags, !Flags::DF),
                    FlagOp::Std => self.b.bin_c(Bin::Or, flags, Flags::DF),
                };
            }
            Op::Extend { narrow } => {
                let (from, to) = if narrow { (Width::W8, Width::W16) } else { (Width::W16, Width::W32) };
                let low = self.old_part(RegRef::accumulator(from));
                let value = self.b.sign_extend(from, low);
                self.set_part(RegRef::accumulator(to), value);
            }
            Op::SignSplit { narrow } => {
                let width = if narrow { Width::W16 } else { Width::W32 };
                let acc = self.old_part(RegRef::accumulator(width));
                let negative = self.b.msb(width, acc);
                let zero = self.b.c(0);
                let fill = self.b.bin(Bin::Sub, zero, negative);
                let fill = self.b.bin_c(Bin::And, fill, width.mask());
                self.set_part(RegRef::low(width, Reg::Edx), fill);
            }
            Op::Xlat { seg, addr } => {
                let al = self.old_part(RegRef::accumulator(Width::W8));
                let offset = self.b.bin(Bin::Add, self.old.get(Reg::Ebx), al);
                let offset = self.wrap(offset, addr);
                let base = self.segment(seg);
                let addr = self.b.bin(Bin::Add, base, offset);
                let value = self.b.load(Width::W8, addr);
                self.set_part(RegRef::accumulator(Width::W8), value);
            }
            Op::Bswap { reg } => self.bswap(reg),
            Op::Nop => {}
            Op::BitScan { reverse, width, dst, src } => {
                let a = self.read(width, src);
                let (found, zero, flags) = self.b.bit_scan(reverse, width, a);
                // 0 なら宛先を変えない。
                let kept = self.old_part(dst);
                let result = self.b.select(zero, kept, found);
                self.status(Flags::STATUS, flags);
                self.set_part(dst, result);
            }
            Op::MulDiv { op: op @ (MulDiv::Div | MulDiv::Idiv), width, src } => self.divide(op == MulDiv::Idiv, width, src),
            Op::MulDiv { op: op @ (MulDiv::Mul | MulDiv::Imul), width, src } => self.multiply(op == MulDiv::Imul, width, src),
            Op::Imul { width, dst, a, b } => {
                let x = self.read(width, a);
                let y = match b {
                    Some(k) => self.b.c(k),
                    None => self.old_part(dst),
                };
                let (result, flags) = self.b.imul(width, x, y);
                self.status(Flags::STATUS, flags);
                self.set_part(dst, result);
            }
            // つないだシフト、ビット検査、交換して加算・
            // 比較して交換、8 つのレジスタ・EFLAGS の積み下ろし (TF を変えうる)、文字列命令、例外は
            // 持ち上げない。body が扱う命令はここへ来ない。
            Op::Alu { .. }
            | Op::Test { .. }
            | Op::Mov { .. }
            | Op::MovExtend { .. }
            | Op::Lea { .. }
            | Op::Xchg { .. }
            | Op::Unary { .. }
            | Op::Shift { .. }
            | Op::Setcc { .. }
            | Op::Cmov { .. }
            | Op::Push { .. }
            | Op::Pop { .. }
            | Op::Leave
            | Op::DoubleShift { .. }
            | Op::Bit { .. }
            | Op::Xadd { .. }
            | Op::Cmpxchg { .. }
            | Op::Cmpxchg8b { .. }
            | Op::Pushad
            | Op::Popad
            | Op::Pushf { .. }
            | Op::Popf { .. }
            | Op::Str { .. }
            | Op::Trap(_)
            | Op::Into
            | Op::X87(_)
            | Op::Sse(_)
            | Op::Mmx(_)
            | Op::Cpuid
            | Op::Rdtsc
            | Op::Call { .. }
            | Op::Jmp { .. }
            | Op::Jcc { .. }
            | Op::Loop { .. }
            | Op::Ret { .. } => return false,
        }
        true
    }

    /// `reg` の四つのバイトの順を逆にする (BSWAP)。
    ///
    /// # 契約
    /// - 後: 参照実行器と同じ BSWAP (フラグは変えない) @test(lifted_blocks_and_their_rewrites_match_the_reference)
    /// - 変える: self.b, self.next
    fn bswap(&mut self, reg: Reg) {
        let x = self.old.get(reg);
        let top = self.b.bin_c(Bin::Shl, x, 24);
        let up = self.b.bin_c(Bin::Shl, x, 8);
        let up = self.b.bin_c(Bin::And, up, 0x00FF_0000);
        let down = self.b.bin_c(Bin::Shr, x, 8);
        let down = self.b.bin_c(Bin::And, down, 0x0000_FF00);
        let bottom = self.b.bin_c(Bin::Shr, x, 24);
        let high = self.b.bin(Bin::Or, top, up);
        let low = self.b.bin(Bin::Or, down, bottom);
        let swapped = self.b.bin(Bin::Or, high, low);
        self.set_reg(reg, swapped);
    }

    /// 累算器を割る (DIV・IDIV、`signed` なら IDIV)。0 で割るか商が収まらなければ #DE の作用で、命令の前の
    /// 状態で抜ける。
    ///
    /// # 契約
    /// - 後: sake-cpu の DIV・IDIV と同じ (0 で割れば #DE (ByZero)、商が幅に収まらなければ #DE (Overflow)、他は低い累算器に商・高い累算器に余り、状態フラグは 0) @test(divisions_in_optimized_blocks_match_the_reference) @test(lifted_blocks_and_their_rewrites_match_the_reference)
    /// - 変える: self.b, self.next
    fn divide(&mut self, signed: bool, width: Width, src: Place) {
        let divisor = self.read(width, src);
        let (low, high) = (RegRef::accumulator(width), RegRef::accumulator_high(width));
        let (a, d) = (self.old_part(low), self.old_part(high));
        let divided = self.b.divide(signed, width, a, d, divisor);
        // 0 で割ることを先に確かめる (参照実行器と同じ順)。
        self.b.trap(divided.zero, Trap::DivideError(DivideError::ByZero));
        self.b.trap(divided.over, Trap::DivideError(DivideError::Overflow));
        // 状態フラグは全て未定義で、参照実行器は 0 にする。
        let none = self.b.c(0);
        self.status(Flags::STATUS, none);
        self.set_part(low, divided.quotient);
        self.set_part(high, divided.remainder);
    }

    /// 累算器 (AL・AX・EAX) と `src` を掛け (`signed` なら符号つき)、積の下位を累算器へ、上位を AH・DX・EDX へ置く。
    ///
    /// # 契約
    /// - 後: 参照実行器の MUL・IMUL (オペランド一つ) と同じ: 累算器に積の下位、AH・DX・EDX に上位、CF・OF は積が下位に収まらなければ立ち、他の状態フラグは 0 @test(lifted_blocks_and_their_rewrites_match_the_reference) @test(sake-wasm::differential kinds::every_kind_of_instruction_runs_the_same_as_the_reference)
    /// - 変える: self.b, self.next
    fn multiply(&mut self, signed: bool, width: Width, src: Place) {
        let x = self.read(width, src);
        let (low, high) = (RegRef::accumulator(width), RegRef::accumulator_high(width));
        let a = self.old_part(low);
        let (product_low, product_high, flags) = self.b.widening(signed, width, a, x);
        self.status(Flags::STATUS, flags);
        self.set_part(low, product_low);
        self.set_part(high, product_high);
    }

    /// # 契約
    /// - 後: 分岐の行き先 `target` の値 (間接なら命令の前の状態から読む)
    /// - 変える: self.b
    fn target(&mut self, target: Target) -> Value {
        match target {
            Target::Direct(addr) => self.b.c(addr),
            Target::Indirect(place) => self.read(Width::W32, place),
        }
    }

    /// 分岐の命令。次の命令のアドレスを返す。分岐でなければ `None`。
    ///
    /// # 契約
    /// - 拒む: 分岐の命令でなければ `None`
    /// - 後: 分岐 `op` を写した次の命令のアドレス (条件つきなら選ぶ値)。CALL は戻り先を積み、RET は戻り先を下ろして ESP を進める @test(lifted_blocks_and_their_rewrites_match_the_reference)
    /// - 変える: self.b, self.next, self.store
    ///
    /// 篩型で絞らない: 次の番地はどの値でも (分岐の計算は 32 ビットで巡回する)
    #[flux_rs::spec(fn(&mut Self, Op, u32) -> Option<Value>)]
    pub(super) fn branch(&mut self, op: Op, next: u32) -> Option<Value> {
        Some(match op {
            Op::Jmp { target } => self.target(target),
            Op::Jcc { cond, target } => {
                let holds = self.cond(cond);
                let taken = self.b.c(target);
                let fall = self.b.c(next);
                self.b.select(holds, taken, fall)
            }
            Op::Call { target } => {
                let target = self.target(target);
                let back = self.b.c(next);
                self.push(back);
                target
            }
            Op::Ret { pop } => {
                let eip = self.pop();
                let esp = self.b.bin_c(Bin::Add, self.next.get(Reg::Esp), u32::from(pop));
                self.set_reg(Reg::Esp, esp);
                eip
            }
            Op::Loop { kind, target, addr } => {
                let taken = self.loop_taken(kind, addr);
                let to = self.b.c(target);
                let fall = self.b.c(next);
                self.b.select(taken, to, fall)
            }
            Op::Alu { .. }
            | Op::Test { .. }
            | Op::Mov { .. }
            | Op::MovExtend { .. }
            | Op::Lea { .. }
            | Op::Xchg { .. }
            | Op::Unary { .. }
            | Op::MulDiv { .. }
            | Op::Imul { .. }
            | Op::Shift { .. }
            | Op::DoubleShift { .. }
            | Op::Bit { .. }
            | Op::BitScan { .. }
            | Op::Bswap { .. }
            | Op::Xadd { .. }
            | Op::Cmpxchg { .. }
            | Op::Cmpxchg8b { .. }
            | Op::Setcc { .. }
            | Op::Cmov { .. }
            | Op::Push { .. }
            | Op::Pop { .. }
            | Op::Pushad
            | Op::Popad
            | Op::Pushf { .. }
            | Op::Popf { .. }
            | Op::Lahf
            | Op::Sahf
            | Op::Flag(_)
            | Op::Extend { .. }
            | Op::SignSplit { .. }
            | Op::Xlat { .. }
            | Op::Leave
            | Op::Str { .. }
            | Op::Nop
            | Op::Trap(_)
            | Op::Into
            | Op::X87(_)
            | Op::Sse(_)
            | Op::Mmx(_)
            | Op::Cpuid
            | Op::Rdtsc => return None,
        })
    }

    /// # 契約
    /// - 後: LOOP の形 `kind` の分岐が成り立つか (0 か 1)。JECXZ 以外は ECX (16 ビットの番地なら CX) を一つ減らす
    /// - 変える: self.b, self.next
    fn loop_taken(&mut self, kind: LoopKind, addr: AddrSize) -> Value {
        let counter = addr.reg(Reg::Ecx);
        let ecx = self.old_part(counter);
        let zero = self.b.c(0);
        if kind == LoopKind::Jecxz {
            return self.b.bin(Bin::Eq, ecx, zero);
        }
        let ecx = self.b.bin_c(Bin::Sub, ecx, 1);
        let ecx = self.wrap(ecx, addr);
        self.set_part(counter, ecx);
        let ended = self.b.bin(Bin::Eq, ecx, zero);
        let more = self.b.not1(ended);
        let zf = self.b.flag(self.old.flags, Flags::ZF);
        match kind {
            LoopKind::Loope => self.b.bin(Bin::And, more, zf),
            LoopKind::Loopne => {
                let clear = self.b.not1(zf);
                self.b.bin(Bin::And, more, clear)
            }
            LoopKind::Loop | LoopKind::Jecxz => more,
        }
    }
}
