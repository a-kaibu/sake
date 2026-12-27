//! スタックの積み下ろし。

use sake_cpu::inst::{Place, Value};
use sake_cpu::{Reg, RegRef, Width};
use wasm_encoder::Instruction;
use crate::abi::{Code, Import, SCRATCH};
use crate::emit::Emit;

/// # 契約
/// - 後: PUSH の作用を書く: ESP を 4 減らした所へ `src` の値を書く @test(every_kind_of_instruction_runs_the_same_as_the_reference)
#[flux_rs::spec(fn(&mut Emit, u32, Value) -> ())]
pub(in crate::emit::ops) fn push(e: &mut Emit, eip: u32, src: Value) {
    let value = e.value(Width::W32, src, eip);
    e.push(value, eip);
    e.commit();
}

/// # 契約
/// - 後: POP の作用を書く: 積んだ値を下ろして `dst` へ書く。メモリの宛先のアドレスは ESP を進めた後の値で計算する @test(every_kind_of_instruction_runs_the_same_as_the_reference)
#[flux_rs::spec(fn(&mut Emit, u32, Place) -> ())]
pub(in crate::emit::ops) fn pop(e: &mut Emit, eip: u32, dst: Place) {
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
#[flux_rs::spec(fn(narrow: bool) -> u32[if narrow { 2 } else { 4 }])]
pub(super) const fn slot_bytes(narrow: bool) -> u32 {
    if narrow { 2 } else { 4 }
}

/// # 契約
/// - 後: PUSHAD (`narrow` なら PUSHA) の作用を書く: 命令の前の 8 つのレジスタ (PUSHA は下の 16 ビット) を [`Reg::STACKED`] の順に積む (一つの書き込み) @test(every_kind_of_instruction_runs_the_same_as_the_reference)
#[flux_rs::spec(fn(&mut Emit, bool, u32) -> ())]
pub(in crate::emit::ops) fn pushad(e: &mut Emit, narrow: bool, eip: u32) {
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
#[flux_rs::spec(fn(&mut Emit, bool, u32) -> ())]
pub(in crate::emit::ops) fn popad(e: &mut Emit, narrow: bool, eip: u32) {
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
#[flux_rs::spec(fn(&mut Emit, bool, u32) -> ())]
pub(in crate::emit::ops) fn pushf(e: &mut Emit, narrow: bool, eip: u32) {
    e.old_flags();
    e.call(Import::Pushed);
    let value = e.keep();
    e.push_width(if narrow { Width::W16 } else { Width::W32 }, value, eip);
    e.commit();
}

/// # 契約
/// - 後: POPFD (`narrow` なら POPFW) の作用を書く: 下ろした値 (POPFW は今の EFLAGS の上の 16 ビットを継いだもの) を popped の import で EFLAGS にし、TF が変わりうるのでブロックを終えて次の命令 `next` で Next で抜ける @test(every_kind_of_instruction_runs_the_same_as_the_reference)
#[flux_rs::spec(fn(&mut Emit, bool, u32, u32) -> ())]
pub(in crate::emit::ops) fn popf(e: &mut Emit, narrow: bool, eip: u32, next: u32) {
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
