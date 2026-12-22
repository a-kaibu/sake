//! スタック・フラグ・分岐・例外の命令。

use sake_cpu::alu::Cond;
use sake_cpu::inst::{AddrSize, FlagOp, LoopKind, Place, Seg, Target, Trap, Value};
use sake_cpu::{Flags, Reg, RegRef, Width};
use wasm_encoder::Instruction;

use crate::abi::{Code, Import, SCRATCH};
use crate::emit::{Emit, Local};

/// # 契約
/// - 後: PUSH の作用を書く: ESP を 4 減らした所へ `src` の値を書く @test(every_kind_of_instruction_runs_the_same_as_the_reference)
/// - 変える: e.code, e.depth, e.max_temp, e.next_temp, e.shadow
///
/// 篩型で絞らない: 整数はどの値でも (命令を書くだけ)
#[flux_rs::spec(fn(&mut Emit, u32, Value) -> ())]
pub(super) fn push(e: &mut Emit, eip: u32, src: Value) {
    let value = e.value(Width::W32, src, eip);
    e.push(value, eip);
    e.commit();
}

/// # 契約
/// - 後: POP の作用を書く: 積んだ値を下ろして `dst` へ書く。メモリの宛先のアドレスは ESP を進めた後の値で計算する @test(every_kind_of_instruction_runs_the_same_as_the_reference)
/// - 変える: e.code, e.depth, e.max_temp, e.next_temp, e.shadow
///
/// 篩型で絞らない: 整数はどの値でも (命令を書くだけ)
#[flux_rs::spec(fn(&mut Emit, u32, Place) -> ())]
pub(super) fn pop(e: &mut Emit, eip: u32, dst: Place) {
    let value = e.pop(eip);
    match dst {
        Place::Reg(reg) => e.set_part(reg, value),
        // メモリの宛先のアドレスは、ESP を進めた後の値で計算する。
        Place::Mem(mem) => {
            let addr = e.address(mem, true);
            e.store(Width::W32, addr, value, eip);
        }
    }
    e.commit();
}

/// PUSHAD・POPAD (`narrow` なら PUSHA・POPA) の、受け渡しの領域での一つのレジスタの幅。
///
/// # 契約
/// - 後: `narrow` なら 2 バイト、そうでなければ 4 バイト @flux
#[flux_rs::spec(fn(narrow: bool) -> u32[if narrow { 2 } else { 4 }])]
const fn slot_bytes(narrow: bool) -> u32 {
    if narrow { 2 } else { 4 }
}

/// # 契約
/// - 後: PUSHAD (`narrow` なら PUSHA) の作用を書く: 命令の前の 8 つのレジスタ (PUSHA は下の 16 ビット) を [`Reg::STACKED`] の順に積む (一つの書き込み) @test(every_kind_of_instruction_runs_the_same_as_the_reference)
/// - 変える: e.code, e.depth, e.max_temp, e.next_temp, e.shadow
///
/// 篩型で絞らない: 整数はどの値でも (命令を書くだけ)
#[flux_rs::spec(fn(&mut Emit, bool, u32) -> ())]
pub(super) fn pushad(e: &mut Emit, narrow: bool, eip: u32) {
    let each = slot_bytes(narrow);
    let len = each.saturating_mul(8);
    e.old_reg(Reg::Esp);
    e.konst(len);
    e.op(Instruction::I32Sub);
    let esp = e.keep();
    for (slot, reg) in (0u32..).zip(Reg::STACKED) {
        let at = SCRATCH.saturating_add(slot.saturating_mul(each));
        e.konst(0);
        e.old_reg(reg);
        e.op(if narrow { Instruction::I32Store16(crate::emit::at(at, 1)) } else { Instruction::I32Store(crate::emit::at(at, 2)) });
    }
    e.block_transfer(Import::Store, esp, len, eip);
    e.set_reg(Reg::Esp, esp);
    e.commit();
}

/// # 契約
/// - 後: POPAD (`narrow` なら POPA) の作用を書く: 8 つのレジスタ (POPA は下の 16 ビットだけ) を下ろす (ESP の値は捨てる) @test(every_kind_of_instruction_runs_the_same_as_the_reference)
/// - 変える: e.code, e.depth, e.max_temp, e.next_temp, e.shadow
///
/// 篩型で絞らない: 整数はどの値でも (命令を書くだけ)
#[flux_rs::spec(fn(&mut Emit, bool, u32) -> ())]
pub(super) fn popad(e: &mut Emit, narrow: bool, eip: u32) {
    let each = slot_bytes(narrow);
    let len = each.saturating_mul(8);
    let width = if narrow { Width::W16 } else { Width::W32 };
    e.old_reg(Reg::Esp);
    let esp = e.keep();
    e.block_transfer(Import::Load, esp, len, eip);
    for (slot, reg) in (0u32..).zip(Reg::STACKED) {
        let at = SCRATCH.saturating_add(slot.saturating_mul(each));
        e.konst(0);
        e.op(if narrow { Instruction::I32Load16U(crate::emit::at(at, 1)) } else { Instruction::I32Load(crate::emit::at(at, 2)) });
        let value = e.keep();
        e.set_part(RegRef::low(width, reg), value);
    }
    // 積んであった ESP は捨てる。
    e.get(esp);
    e.konst(len);
    e.op(Instruction::I32Add);
    let after = e.keep();
    e.set_reg(Reg::Esp, after);
    e.commit();
}

/// # 契約
/// - 後: PUSHFD (`narrow` なら PUSHFW) の作用を書く: pushed の import の値 (PUSHFW は下の 16 ビット) を積む @test(every_kind_of_instruction_runs_the_same_as_the_reference)
/// - 変える: e.code, e.depth, e.max_temp, e.next_temp, e.shadow
///
/// 篩型で絞らない: 整数はどの値でも (命令を書くだけ)
#[flux_rs::spec(fn(&mut Emit, bool, u32) -> ())]
pub(super) fn pushf(e: &mut Emit, narrow: bool, eip: u32) {
    e.old_flags();
    e.call(Import::Pushed);
    let value = e.keep();
    e.push_width(if narrow { Width::W16 } else { Width::W32 }, value, eip);
    e.commit();
}

/// # 契約
/// - 後: POPFD (`narrow` なら POPFW) の作用を書く: 下ろした値 (POPFW は今の EFLAGS の上の 16 ビットを継いだもの) を popped の import で EFLAGS にし、TF が変わりうるのでブロックを終えて次の命令 `next` で Next で抜ける @test(every_kind_of_instruction_runs_the_same_as_the_reference)
/// - 変える: e.code, e.depth, e.max_temp, e.next_temp, e.shadow
///
/// 篩型で絞らない: 整数はどの値でも (命令を書くだけ)
#[flux_rs::spec(fn(&mut Emit, bool, u32, u32) -> ())]
pub(super) fn popf(e: &mut Emit, narrow: bool, eip: u32, next: u32) {
    let value = e.pop_width(if narrow { Width::W16 } else { Width::W32 }, eip);
    let flags = e.shadow_flags();
    e.old_flags();
    e.get(value);
    if narrow {
        e.old_flags();
        e.konst(0xFFFF_0000);
        e.op(Instruction::I32And);
        e.op(Instruction::I32Or);
    }
    e.call(Import::Popped);
    e.set(flags);
    e.commit();
    // TF が変わったかもしれない。ブロックを終えて、次の命令の前に確かめ直す。
    e.exit(Code::Next, next);
}

/// # 契約
/// - 後: LAHF の作用を書く: EFLAGS の下位 8 ビットを AH へ書く @test(every_kind_of_instruction_runs_the_same_as_the_reference)
/// - 変える: e.code, e.max_temp, e.next_temp, e.shadow
pub(super) fn lahf(e: &mut Emit) {
    e.old_flags();
    e.konst(Flags::LAHF);
    e.op(Instruction::I32And);
    e.konst(2);
    e.op(Instruction::I32Or);
    let low = e.keep();
    e.set_part(RegRef::AH, low);
    e.commit();
}

/// # 契約
/// - 後: SAHF の作用を書く: AH を EFLAGS の SF・ZF・AF・PF・CF へ書く @test(every_kind_of_instruction_runs_the_same_as_the_reference)
/// - 変える: e.code, e.max_temp, e.next_temp, e.shadow
pub(super) fn sahf(e: &mut Emit) {
    e.old_part(RegRef::AH);
    let ah = e.keep();
    e.konst(Flags::LAHF);
    let mask = e.keep();
    e.apply(mask, ah);
    e.commit();
}

/// # 契約
/// - 後: 旗の命令 `op` (CLC・STC・CMC・CLD・STD) の作用を書く @test(every_kind_of_instruction_runs_the_same_as_the_reference)
/// - 変える: e.code, e.max_temp, e.next_temp, e.shadow
pub(super) fn flag(e: &mut Emit, op: FlagOp) {
    match op {
        FlagOp::Clc => e.apply_const(Flags::CF, 0),
        FlagOp::Stc => e.apply_const(Flags::CF, Flags::CF),
        FlagOp::Cld => e.apply_const(Flags::DF, 0),
        FlagOp::Std => e.apply_const(Flags::DF, Flags::DF),
        FlagOp::Cmc => {
            e.konst(Flags::CF);
            let mask = e.keep();
            e.old_flags();
            e.op(Instruction::I32Const(-1));
            e.op(Instruction::I32Xor);
            let value = e.keep();
            e.apply(mask, value);
        }
    }
    e.commit();
}

/// # 契約
/// - 後: CBW・CWDE の作用を書く (`narrow` なら AL を AX へ) @test(every_kind_of_instruction_runs_the_same_as_the_reference)
/// - 変える: e.code, e.max_temp, e.next_temp, e.shadow
pub(super) fn extend(e: &mut Emit, narrow: bool) {
    let (from, to) = if narrow { (Width::W8, Width::W16) } else { (Width::W16, Width::W32) };
    e.old_part(RegRef::accumulator(from));
    e.op(if narrow { Instruction::I32Extend8S } else { Instruction::I32Extend16S });
    let value = e.keep();
    e.set_part(RegRef::accumulator(to), value);
    e.commit();
}

/// # 契約
/// - 後: CWD・CDQ の作用を書く (`narrow` なら AX の符号を DX へ) @test(every_kind_of_instruction_runs_the_same_as_the_reference)
/// - 変える: e.code, e.max_temp, e.next_temp, e.shadow
pub(super) fn sign_split(e: &mut Emit, narrow: bool) {
    let width = if narrow { Width::W16 } else { Width::W32 };
    e.konst(width.mask());
    e.konst(0);
    e.old_part(RegRef::accumulator(width));
    e.konst(width.sign());
    e.op(Instruction::I32And);
    e.op(Instruction::Select);
    let value = e.keep();
    e.set_part(RegRef::accumulator_high(width), value);
    e.commit();
}

/// # 契約
/// - 後: XLAT の作用を書く: EBX + AL の番地のバイトを AL へ読む @test(every_kind_of_instruction_runs_the_same_as_the_reference)
/// - 変える: e.code, e.depth, e.max_temp, e.next_temp, e.shadow
///
/// 篩型で絞らない: 整数はどの値でも (命令を書くだけ)
#[flux_rs::spec(fn(&mut Emit, u32, Seg, AddrSize) -> ())]
pub(super) fn xlat(e: &mut Emit, eip: u32, seg: Seg, addr: AddrSize) {
    e.segment(seg);
    e.old_reg(Reg::Ebx);
    e.old_part(RegRef::accumulator(Width::W8));
    e.op(Instruction::I32Add);
    e.wrap(addr);
    e.op(Instruction::I32Add);
    let addr = e.keep();
    let value = e.load(Width::W8, addr, eip);
    e.set_part(RegRef::accumulator(Width::W8), value);
    e.commit();
}

/// # 契約
/// - 後: CALL の作用を書く: 戻り先 `next` を積み、行き先で Next で抜ける @test(every_kind_of_instruction_runs_the_same_as_the_reference)
/// - 変える: e.code, e.depth, e.max_temp, e.next_temp, e.shadow
///
/// 篩型で絞らない: 整数はどの値でも (命令を書くだけ)
#[flux_rs::spec(fn(&mut Emit, u32, u32, Target) -> ())]
pub(super) fn call(e: &mut Emit, eip: u32, next: u32, target: Target) {
    let target = target_of(e, target, eip);
    e.konst(next);
    let back = e.keep();
    e.push(back, eip);
    e.commit();
    e.exit_at(Code::Next, target);
}

/// # 契約
/// - 後: JMP の作用を書く: 行き先で Next で抜ける @test(every_kind_of_instruction_runs_the_same_as_the_reference)
/// - 変える: e.code, e.depth, e.max_temp, e.next_temp, e.shadow
///
/// 篩型で絞らない: 整数はどの値でも (命令を書くだけ)
#[flux_rs::spec(fn(&mut Emit, u32, Target) -> ())]
pub(super) fn jmp(e: &mut Emit, eip: u32, target: Target) {
    let target = target_of(e, target, eip);
    e.commit();
    e.exit_at(Code::Next, target);
}

/// # 契約
/// - 後: Jcc の作用を書く: 条件が成り立てば `target`、でなければ `next` で抜ける @test(every_kind_of_instruction_runs_the_same_as_the_reference)
/// - 変える: e.code, e.depth, e.max_temp, e.next_temp, e.shadow
///
/// 篩型で絞らない: 整数はどの値でも (命令を書くだけ)
#[flux_rs::spec(fn(&mut Emit, u32, Cond, u32) -> ())]
pub(super) fn jcc(e: &mut Emit, next: u32, cond: Cond, target: u32) {
    let taken = e.cond(cond);
    e.konst(target);
    let then = e.keep();
    e.branch(taken, then, next);
}

/// # 契約
/// - 後: RET の作用を書く: 戻り先を下ろし、ESP をさらに `pop` 進めて、戻り先で抜ける @test(every_kind_of_instruction_runs_the_same_as_the_reference)
/// - 変える: e.code, e.depth, e.max_temp, e.next_temp, e.shadow
///
/// 篩型で絞らない: 整数はどの値でも (命令を書くだけ)
#[flux_rs::spec(fn(&mut Emit, u32, u16) -> ())]
pub(super) fn ret(e: &mut Emit, eip: u32, pop: u16) {
    let back = e.pop(eip);
    e.next_reg(Reg::Esp);
    e.konst(u32::from(pop));
    e.op(Instruction::I32Add);
    let esp = e.keep();
    e.set_reg(Reg::Esp, esp);
    e.commit();
    e.exit_at(Code::Next, back);
}

/// # 契約
/// - 後: LEAVE の作用を書く: ESP を EBP にし、EBP を下ろす @test(every_kind_of_instruction_runs_the_same_as_the_reference)
/// - 変える: e.code, e.depth, e.max_temp, e.next_temp, e.shadow
///
/// 篩型で絞らない: 整数はどの値でも (命令を書くだけ)
#[flux_rs::spec(fn(&mut Emit, u32) -> ())]
pub(super) fn leave(e: &mut Emit, eip: u32) {
    e.old_reg(Reg::Ebp);
    let ebp = e.keep();
    e.set_reg(Reg::Esp, ebp);
    let value = e.pop(eip);
    e.set_reg(Reg::Ebp, value);
    e.commit();
}

/// # 契約
/// - 後: トラップの命令の作用を書く: トラップ `trap` を書き、Trap で抜ける。#DE・#UD・#GP・長すぎる命令・#MF・#XM は EIP を命令の先頭のまま、INT3・INTO・INT n・単一ステップは命令を完了して EIP を `next` にする @test(every_kind_of_instruction_runs_the_same_as_the_reference)
/// - 変える: e.code, e.max_temp, e.next_temp, e.shadow
///
/// 篩型で絞らない: 整数はどの値でも (命令を書くだけ)
#[flux_rs::spec(fn(&mut Emit, u32, u32, Trap) -> ())]
pub(super) fn trap(e: &mut Emit, eip: u32, next: u32, trap: Trap) {
    match trap {
    Trap::DivideError(_)
    | Trap::InvalidOpcode
    | Trap::Privileged
    | Trap::TooLong
    | Trap::FloatError(_)
    | Trap::SimdError(_)
    | Trap::Protection => {
        e.trap(trap);
        e.exit(Code::Trap, eip);
    }
    Trap::Breakpoint | Trap::Overflow | Trap::Interrupt(_) | Trap::SingleStep => {
        e.commit();
        e.trap(trap);
        e.exit(Code::Trap, next);
    }
    }
}

/// セグメントレジスタの MOV。セレクタは参照実行器の状態にあるので、命令の前で抜ける。
///
/// # 契約
/// - 後: 参照実行器に `eip` の命令から任せて抜けるコードが出力の後ろに付いた @test(every_kind_of_instruction_runs_the_same_as_the_reference)
/// - 変える: e
///
/// 篩型で絞らない: 番地はどの値でも
#[flux_rs::spec(fn(&mut Emit, u32) -> ())]
pub(super) fn segment(e: &mut Emit, eip: u32) {
    e.exit(Code::Interpret, eip);
}

/// # 契約
/// - 後: INTO の作用を書く: OF が立っていれば #OF のトラップで `next` を EIP として抜ける @test(every_kind_of_instruction_runs_the_same_as_the_reference)
/// - 変える: e.code, e.depth, e.max_temp, e.next_temp, e.shadow
///
/// 篩型で絞らない: 整数はどの値でも (命令を書くだけ)
#[flux_rs::spec(fn(&mut Emit, u32) -> ())]
pub(super) fn into_overflow(e: &mut Emit, next: u32) {
    e.commit();
    e.old_flag(Flags::OF);
    e.open_if();
    e.trap(Trap::Overflow);
    e.exit(Code::Trap, next);
    e.close();
    e.exit(Code::Next, next);
}

/// # 契約
/// - 後: 分岐の行き先 `target` の局所変数 (間接なら命令の前の状態から読む) @test(every_kind_of_instruction_runs_the_same_as_the_reference)
/// - 変える: e.code, e.depth, e.max_temp, e.next_temp
///
/// 篩型で絞らない: 整数はどの値でも (命令を書くだけ)
#[flux_rs::spec(fn(&mut Emit, Target, u32) -> Local)]
fn target_of(e: &mut Emit, target: Target, eip: u32) -> Local {
    match target {
        Target::Direct(addr) => {
            e.konst(addr);
            e.keep()
        }
        Target::Indirect(place) => e.read(Width::W32, place, eip),
    }
}

/// # 契約
/// - 後: LOOP・LOOPE・LOOPNE・JECXZ の作用を書く: JECXZ 以外は ECX を減らし、成り立てば `target`、でなければ `next` で抜ける @test(every_kind_of_instruction_runs_the_same_as_the_reference)
/// - 変える: e.code, e.depth, e.max_temp, e.next_temp, e.shadow
///
/// 篩型で絞らない: 整数はどの値でも (命令を書くだけ)
#[flux_rs::spec(fn(&mut Emit, u32, LoopKind, u32, AddrSize) -> ())]
pub(super) fn looping(e: &mut Emit, next: u32, kind: LoopKind, target: u32, addr: AddrSize) {
    let taken = match kind {
        LoopKind::Jecxz => {
            e.old_part(addr.reg(Reg::Ecx));
            e.op(Instruction::I32Eqz);
            e.keep()
        }
        LoopKind::Loop | LoopKind::Loope | LoopKind::Loopne => {
            e.count_down(addr);
            match kind {
                LoopKind::Loope => {
                    e.old_flag(Flags::ZF);
                    e.op(Instruction::I32And);
                }
                LoopKind::Loopne => {
                    e.old_flag(Flags::ZF);
                    e.op(Instruction::I32Eqz);
                    e.op(Instruction::I32And);
                }
                LoopKind::Loop | LoopKind::Jecxz => {}
            }
            e.keep()
        }
    };
    e.konst(target);
    let then = e.keep();
    e.branch(taken, then, next);
}
