//! 命令ごとの Wasm。参照実行器 (sake-cpu の exec) の作用を、同じ順序で書く: 読み出し、演算
//! (import の意味定義)、ただ一度のメモリへの書き込み、レジスタとフラグの影の書き込み。

use sake_cpu::inst::{AddrSize, Count, Op, Place, Value};
use sake_cpu::{Reg, Width};
use wasm_encoder::Instruction;

mod arith;
mod flow;
mod string;

use super::{Emit, Local};
use crate::abi::{Code, Import, cond_code};

/// PUSHAD・POPAD の順。
const PUSHAD: [Reg; 8] = [Reg::Edi, Reg::Esi, Reg::Ebp, Reg::Esp, Reg::Ebx, Reg::Edx, Reg::Ecx, Reg::Eax];

/// 演算の結果 (値と、フラグの変更)。
struct Changed {
    result: Local,
    mask: Local,
    value: Local,
}

impl Emit {
    /// # 契約
    /// - 後: 幅 `width` のビット数を積む命令を足す
    /// - 変える: self.code
    fn width(&mut self, width: Width) {
        self.konst(width.bits());
    }

    /// 結果が (result, mask, value) の import を呼んだ後、スタックから取る。
    ///
    /// # 契約
    /// - 前: `import` は結果が (result, mask, value) の演算 @caller
    /// - 後: `import` を呼び、三つの結果を局所変数に取る命令を足して、その局所変数を返す
    /// - 変える: self.code, self.max_temp, self.next_temp
    fn changed(&mut self, import: Import) -> Changed {
        self.call(import);
        let value = self.keep();
        let mask = self.keep();
        let result = self.keep();
        Changed { result, mask, value }
    }

    /// # 契約
    /// - 後: 命令の前の状態から `place` の幅 `width` の値を読む命令を足し、値の局所変数を返す。メモリの読み出しが失敗したら Fault と `eip` で抜ける
    /// - 変える: self.code, self.depth, self.max_temp, self.next_temp
    ///
    /// 篩型で絞らない: 整数はどの値でも (命令を書くだけ)
    #[flux_rs::spec(fn(&mut Self, Width, Place, u32) -> Local)]
    fn read(&mut self, width: Width, place: Place, eip: u32) -> Local {
        match place {
            Place::Reg(reg) => {
                self.old_part(reg);
                self.keep()
            }
            Place::Mem(mem) => {
                let addr = self.address(mem, false);
                self.load(width, addr, eip)
            }
        }
    }

    /// # 契約
    /// - 後: 相手 `value` の値 (即値は定数) の局所変数を返す
    /// - 変える: self.code, self.depth, self.max_temp, self.next_temp
    ///
    /// 篩型で絞らない: 整数はどの値でも (命令を書くだけ)
    #[flux_rs::spec(fn(&mut Self, Width, Value, u32) -> Local)]
    fn value(&mut self, width: Width, value: Value, eip: u32) -> Local {
        match value {
            Value::Place(place) => self.read(width, place, eip),
            Value::Imm(imm) => {
                self.konst(imm);
                self.keep()
            }
        }
    }

    /// 場所へ書く。メモリなら、ここがその命令のただ一度の書き込みである。
    ///
    /// # 契約
    /// - 後: `value` を `place` へ書く命令を足す (レジスタは影へ、メモリはその命令のただ一度の書き込み)
    /// - 変える: self.code, self.depth, self.max_temp, self.next_temp, self.shadow
    ///
    /// 篩型で絞らない: 整数はどの値でも (命令を書くだけ)
    #[flux_rs::spec(fn(&mut Self, Width, Place, Local, u32) -> ())]
    fn write(&mut self, width: Width, place: Place, value: Local, eip: u32) {
        match place {
            Place::Reg(reg) => self.set_part(reg, value),
            Place::Mem(mem) => {
                let addr = self.address(mem, false);
                self.store(width, addr, value, eip);
            }
        }
    }

    /// # 契約
    /// - 後: 条件 `cond` が命令の前の EFLAGS で成り立つか (0 か 1) を cond の import で計算し、その局所変数を返す
    /// - 変える: self.code, self.max_temp, self.next_temp
    fn cond(&mut self, cond: sake_cpu::alu::Cond) -> Local {
        self.op(Instruction::I32Const(cond_code(cond)));
        self.old_flags();
        self.call(Import::Cond);
        self.keep()
    }

    /// # 契約
    /// - 後: シフトの回数 `count` (CL なら下位 8 ビット) の局所変数を返す
    /// - 変える: self.code, self.max_temp, self.next_temp
    fn count(&mut self, count: Count) -> Local {
        match count {
            Count::Imm(imm) => self.konst(u32::from(imm)),
            Count::Cl => {
                self.old_reg(Reg::Ecx);
                self.konst(0xFF);
                self.op(Instruction::I32And);
            }
        }
        self.keep()
    }

    /// ESP を 4 減らした所へ `value` を積む (ESP は影へ)。
    ///
    /// # 契約
    /// - 後: ESP を 4 減らした所へ `value` を書き、ESP の影を進める命令を足す
    /// - 変える: self.code, self.depth, self.max_temp, self.next_temp, self.shadow
    ///
    /// 篩型で絞らない: 整数はどの値でも (命令を書くだけ)
    #[flux_rs::spec(fn(&mut Self, Local, u32) -> ())]
    fn push(&mut self, value: Local, eip: u32) {
        self.push_width(Width::W32, value, eip);
    }

    /// ESP を `width` のバイトの数だけ減らした所へ `value` の下の `width` を積む (ESP は影へ)。
    ///
    /// # 契約
    /// - 後: ESP を減らした所へ `value` を書き、ESP の影を進める命令を足す
    /// - 変える: self.code, self.depth, self.max_temp, self.next_temp, self.shadow
    ///
    /// 篩型で絞らない: 整数はどの値でも (命令を書くだけ)
    #[flux_rs::spec(fn(&mut Self, Width, Local, u32) -> ())]
    fn push_width(&mut self, width: Width, value: Local, eip: u32) {
        self.next_reg(Reg::Esp);
        self.konst(width.bytes());
        self.op(Instruction::I32Sub);
        let esp = self.keep();
        self.store(width, esp, value, eip);
        self.set_reg(Reg::Esp, esp);
    }

    /// 積んだ値を下ろし、ESP を進める (影へ)。
    ///
    /// # 契約
    /// - 後: ESP から読んだ値の局所変数を返し、ESP の影を 4 進める命令を足す
    /// - 変える: self.code, self.depth, self.max_temp, self.next_temp, self.shadow
    ///
    /// 篩型で絞らない: 整数はどの値でも (命令を書くだけ)
    #[flux_rs::spec(fn(&mut Self, u32) -> Local)]
    fn pop(&mut self, eip: u32) -> Local {
        self.pop_width(Width::W32, eip)
    }

    /// 積んだ `width` の値を下ろし (上は 0)、ESP を進める (影へ)。
    ///
    /// # 契約
    /// - 後: ESP から読んだ値の局所変数を返し、ESP の影を `width` のバイトの数だけ進める命令を足す
    /// - 変える: self.code, self.depth, self.max_temp, self.next_temp, self.shadow
    ///
    /// 篩型で絞らない: 整数はどの値でも (命令を書くだけ)
    #[flux_rs::spec(fn(&mut Self, Width, u32) -> Local)]
    fn pop_width(&mut self, width: Width, eip: u32) -> Local {
        self.next_reg(Reg::Esp);
        let esp = self.keep();
        let value = self.load(width, esp, eip);
        self.get(esp);
        self.konst(width.bytes());
        self.op(Instruction::I32Add);
        let after = self.keep();
        self.set_reg(Reg::Esp, after);
        value
    }

    /// ECX (16 ビットの番地なら CX) を一つ減らし (影へ)、減らした数が 0 でないかをスタックに積む (LOOP と
    /// REP の回数)。CX の 0 から 1 を引いた値は 2^16 で回すと 0xFFFF で、回す前も 0 でないので、比べる前に回さない。
    ///
    /// # 契約
    /// - 後: ECX (CX) を一つ減らして影へ書き、減らした数が 0 でないかを積む命令を足す
    /// - 変える: self.code, self.max_temp, self.next_temp, self.shadow
    fn count_down(&mut self, addr: AddrSize) {
        let counter = addr.reg(Reg::Ecx);
        self.old_part(counter);
        self.konst(1);
        self.op(Instruction::I32Sub);
        let ecx = self.keep();
        self.set_part(counter, ecx);
        self.get(ecx);
        self.konst(0);
        self.op(Instruction::I32Ne);
    }

    /// 0 でなければ `then` の EIP、0 なら `next` の EIP で抜ける (スタックの上の値で選ぶ)。
    ///
    /// # 契約
    /// - 後: 影を写してから、`taken` が 0 でなければ `then` の EIP、0 なら `next` の EIP で Next で抜ける命令を足す
    /// - 変える: self.code, self.depth, self.max_temp, self.next_temp, self.shadow
    ///
    /// 篩型で絞らない: 整数はどの値でも (命令を書くだけ)
    #[flux_rs::spec(fn(&mut Self, Local, Local, u32) -> ())]
    fn branch(&mut self, taken: Local, then: Local, next: u32) {
        self.commit();
        self.get(taken);
        self.open_if();
        self.exit_at(Code::Next, then);
        self.close();
        self.exit(Code::Next, next);
    }
}

/// 一つの命令。`eip` は命令の先頭、`next` は次の命令。
///
/// # 契約
/// - 前: `next` は命令 `op` の次の命令のアドレス @caller
/// - 後: 命令 `op` の作用を参照実行器と同じ意味で書く (x87・SSE の命令は Interpret で抜け、分岐は抜ける)。命令の終わりで影を写して命令の数を増やす @test(every_kind_of_instruction_runs_the_same_as_the_reference)
/// - 変える: e
///
/// 篩型で絞らない: 整数はどの値でも (命令を書くだけ)
#[flux_rs::spec(fn(&mut Emit, u32, u32, Op) -> ())]
pub(super) fn instruction(e: &mut Emit, eip: u32, next: u32, op: Op) {
    match op {
        Op::Alu { op, width, dst, src } => arith::alu(e, eip, op, width, dst, src),
        Op::Test { width, a, b } => arith::test(e, eip, width, a, b),
        Op::Mov { width, dst, src } => arith::mov(e, eip, width, dst, src),
        Op::MovExtend { signed, width: _, from, dst, src } => arith::mov_extend(e, eip, signed, from, dst, src),
        Op::Lea { dst, mem } => arith::lea(e, dst, mem),
        Op::Xchg { width, a, b } => arith::xchg(e, eip, width, a, b),
        Op::Unary { op, width, dst } => arith::unary(e, eip, op, width, dst),
        Op::MulDiv { op, width, src } => arith::mul_div(e, eip, op, width, src),
        Op::Imul { width, dst, a, b } => arith::imul(e, eip, width, dst, a, b),
        Op::Shift { op, width, dst, count } => arith::shift(e, eip, op, width, dst, count),
        Op::DoubleShift { left, width, dst, src, count } => arith::double_shift(e, eip, left, width, dst, src, count),
        Op::Bit { op, width, base, index } => arith::bit(e, eip, op, width, base, index),
        Op::BitScan { reverse, width, dst, src } => arith::bit_scan(e, eip, reverse, width, dst, src),
        Op::Bswap { reg } => arith::bswap(e, reg),
        Op::Xadd { width, dst, src } => arith::xadd(e, eip, width, dst, src),
        Op::Cmpxchg { width, dst, src } => arith::cmpxchg(e, eip, width, dst, src),
        Op::Setcc { cond, dst } => arith::setcc(e, eip, cond, dst),
        Op::Cmov { cond, width, dst, src } => arith::cmov(e, eip, cond, width, dst, src),
        Op::Push { src } => flow::push(e, eip, src),
        Op::Pop { dst } => flow::pop(e, eip, dst),
        Op::Pushad => flow::pushad(e, eip),
        Op::Popad => flow::popad(e, eip),
        Op::Pushf { narrow } => flow::pushf(e, narrow, eip),
        Op::Popf { narrow } => flow::popf(e, narrow, eip, next),
        Op::Lahf => flow::lahf(e),
        Op::Sahf => flow::sahf(e),
        Op::Flag(op) => flow::flag(e, op),
        Op::Extend { narrow } => flow::extend(e, narrow),
        Op::SignSplit { narrow } => flow::sign_split(e, narrow),
        Op::Xlat { seg, addr } => flow::xlat(e, eip, seg, addr),
        Op::Call { target } => flow::call(e, eip, next, target),
        Op::Jmp { target } => flow::jmp(e, eip, target),
        Op::Jcc { cond, target } => flow::jcc(e, next, cond, target),
        Op::Loop { kind, target, addr } => flow::looping(e, next, kind, target, addr),
        Op::Ret { pop } => flow::ret(e, eip, pop),
        Op::Leave => flow::leave(e, eip),
        Op::Str { op, width, rep, seg, addr } => string::string(e, eip, next, string::Str { op, width, rep, seg, addr }),
        Op::Nop => e.commit(),
        Op::Trap(trap) => flow::trap(e, eip, next, trap),
        Op::Into => flow::into_overflow(e, next),
        // x87 の状態はブロックの外 (参照実行器) にある。命令の前で抜けて、参照実行器が実行する。
        Op::X87(_) | Op::Sse(_) | Op::Mmx(_) | Op::CmpxchgPair { .. } | Op::Cpuid | Op::Rdtsc | Op::StoreSegment { .. } | Op::LoadSegment { .. } => e.exit(Code::Interpret, eip),
        }
}
