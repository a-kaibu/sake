//! シフト、ビット走査、バイトの反転の命令。

use sake_cpu::alu::Shift;
use sake_cpu::inst::{Count, Place};
use sake_cpu::{Reg, RegRef, Width};
use wasm_encoder::Instruction;
use crate::abi::{Import, shift_code};
use crate::emit::Emit;

/// # 契約
/// - 後: シフト・回転 `op` の作用を書く: 回数 0 ならフラグも値も変えない @test(every_kind_of_instruction_runs_the_same_as_the_reference)
#[flux_rs::spec(fn(&mut Emit, u32, Shift, Width, Place, Count) -> ())]
pub(in crate::emit::ops) fn shift(e: &mut Emit, eip: u32, op: Shift, width: Width, dst: Place, count: Count) {
    let a = e.read(width, dst, eip);
    let count = e.count(count);
    e.op(Instruction::I32Const(shift_code(op)));
    e.width(width);
    e.get(a);
    e.get(count);
    e.old_flags();
    let changed = e.changed(Import::Shift);
    e.write(width, dst, changed.result, eip);
    e.apply(changed.mask, changed.value);
    e.commit();
}

/// # 契約
/// - 後: SHLD・SHRD の作用を書く @test(every_kind_of_instruction_runs_the_same_as_the_reference)
#[flux_rs::spec(fn(&mut Emit, u32, bool, Width, Place, RegRef, Count) -> ())]
pub(in crate::emit::ops) fn double_shift(e: &mut Emit, eip: u32, left: bool, width: Width, dst: Place, src: RegRef, count: Count) {
    let a = e.read(width, dst, eip);
    let count = e.count(count);
    e.konst(u32::from(left));
    e.width(width);
    e.get(a);
    e.old_part(src);
    e.get(count);
    let changed = e.changed(Import::DoubleShift);
    e.write(width, dst, changed.result, eip);
    e.apply(changed.mask, changed.value);
    e.commit();
}

/// # 契約
/// - 後: BSF・BSR の作用を書く: 見つかったときだけ `dst` を書き、ZF を入れる @test(every_kind_of_instruction_runs_the_same_as_the_reference)
#[flux_rs::spec(fn(&mut Emit, u32, bool, Width, RegRef, Place) -> ())]
pub(in crate::emit::ops) fn bit_scan(e: &mut Emit, eip: u32, reverse: bool, width: Width, dst: RegRef, src: Place) {
    let value = e.read(width, src, eip);
    e.konst(u32::from(reverse));
    e.width(width);
    e.get(value);
    e.call(Import::BitScan);
    let (flag_value, flag_mask, index, found) = (e.keep(), e.keep(), e.keep(), e.keep());
    e.set_part_when(found, dst, index);
    e.apply(flag_mask, flag_value);
    e.commit();
}

/// # 契約
/// - 後: BSWAP の作用を書く: レジスタ `reg` のバイトの順を逆にする @test(every_kind_of_instruction_runs_the_same_as_the_reference)
pub(in crate::emit::ops) fn bswap(e: &mut Emit, reg: Reg) {
    // バイトの順を逆にする: 各バイトを取り出して置き直す。
    e.old_reg(reg);
    let value = e.keep();
    e.konst(0);
    for (from, to) in [(0u32, 24u32), (8, 16), (16, 8), (24, 0)] {
        e.get(value);
        e.konst(from);
        e.op(Instruction::I32ShrU);
        e.konst(0xFF);
        e.op(Instruction::I32And);
        e.konst(to);
        e.op(Instruction::I32Shl);
        e.op(Instruction::I32Or);
    }
    let swapped = e.keep();
    e.set_reg(reg, swapped);
    e.commit();
}
