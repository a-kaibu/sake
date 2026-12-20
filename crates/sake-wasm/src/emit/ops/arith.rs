//! 演算・代入・ビットの命令。

use sake_cpu::alu::{Cond, Shift};
use sake_cpu::inst::{AddrSize, Alu, BitIndex, BitOp, Count, MemRef, MulDiv, Place, Unary, Value};
use sake_cpu::{Flags, Reg, RegRef, Width};
use wasm_encoder::Instruction;

use crate::abi::{Code, DIVIDE_KIND, Import, muldiv_code, shift_code};
use crate::emit::{Emit, Local};

/// # 契約
/// - 後: 二項演算 `op` (ADD から CMP) の作用を書く: 演算の import で結果とフラグを計算し、CMP 以外は `dst` へ書く @test(every_kind_of_instruction_runs_the_same_as_the_reference)
/// - 変える: e.code, e.depth, e.max_temp, e.next_temp, e.shadow
///
/// 篩型で絞らない: 整数はどの値でも (命令を書くだけ)
#[flux_rs::spec(fn(&mut Emit, u32, Alu, Width, Place, Value) -> ())]
pub(super) fn alu(e: &mut Emit, eip: u32, op: Alu, width: Width, dst: Place, src: Value) {
    let a = e.read(width, dst, eip);
    let b = e.value(width, src, eip);
    let changed = match op {
        Alu::Add | Alu::Adc | Alu::Sub | Alu::Cmp | Alu::Sbb => {
            e.width(width);
            e.get(a);
            e.get(b);
            match op {
                Alu::Adc | Alu::Sbb => e.old_flag(Flags::CF),
                Alu::Add | Alu::Sub | Alu::Cmp | Alu::And | Alu::Or | Alu::Xor => e.konst(0),
            }
            e.changed(if matches!(op, Alu::Add | Alu::Adc) { Import::Add } else { Import::Sub })
        }
        Alu::And | Alu::Or | Alu::Xor => {
            e.width(width);
            e.get(a);
            e.get(b);
            e.op(match op {
                Alu::And => Instruction::I32And,
                Alu::Or => Instruction::I32Or,
                Alu::Xor | Alu::Add | Alu::Adc | Alu::Sub | Alu::Sbb | Alu::Cmp => Instruction::I32Xor,
            });
            e.changed(Import::Logic)
        }
    };
    if op != Alu::Cmp {
        e.write(width, dst, changed.result, eip);
    }
    e.apply(changed.mask, changed.value);
    e.commit();
}

/// # 契約
/// - 後: TEST の作用を書く: ビットごとの積のフラグだけを入れる @test(every_kind_of_instruction_runs_the_same_as_the_reference)
/// - 変える: e.code, e.depth, e.max_temp, e.next_temp, e.shadow
///
/// 篩型で絞らない: 整数はどの値でも (命令を書くだけ)
#[flux_rs::spec(fn(&mut Emit, u32, Width, Place, Value) -> ())]
pub(super) fn test(e: &mut Emit, eip: u32, width: Width, a: Place, b: Value) {
    let a = e.read(width, a, eip);
    let b = e.value(width, b, eip);
    e.width(width);
    e.get(a);
    e.get(b);
    e.op(Instruction::I32And);
    let changed = e.changed(Import::Logic);
    e.apply(changed.mask, changed.value);
    e.commit();
}

/// # 契約
/// - 後: MOV の作用を書く: `src` の値を `dst` へ書く (フラグは変えない) @test(every_kind_of_instruction_runs_the_same_as_the_reference)
/// - 変える: e.code, e.depth, e.max_temp, e.next_temp, e.shadow
///
/// 篩型で絞らない: 整数はどの値でも (命令を書くだけ)
#[flux_rs::spec(fn(&mut Emit, u32, Width, Place, Value) -> ())]
pub(super) fn mov(e: &mut Emit, eip: u32, width: Width, dst: Place, src: Value) {
    let value = e.value(width, src, eip);
    e.write(width, dst, value, eip);
    e.commit();
}

/// # 契約
/// - 後: MOVZX・MOVSX の作用を書く: 幅 `from` の `src` を 0 か符号で広げて `dst` へ書く @test(every_kind_of_instruction_runs_the_same_as_the_reference)
/// - 変える: e.code, e.depth, e.max_temp, e.next_temp, e.shadow
///
/// 篩型で絞らない: 整数はどの値でも (命令を書くだけ)
#[flux_rs::spec(fn(&mut Emit, u32, bool, Width, RegRef, Place) -> ())]
pub(super) fn mov_extend(e: &mut Emit, eip: u32, signed: bool, from: Width, dst: RegRef, src: Place) {
    let value = e.read(from, src, eip);
    if signed {
        e.get(value);
        match from {
            Width::W8 => e.op(Instruction::I32Extend8S),
            Width::W16 => e.op(Instruction::I32Extend16S),
            Width::W32 => {}
        }
        e.set(value);
    }
    e.set_part(dst, value);
    e.commit();
}

/// # 契約
/// - 後: LEA の作用を書く: `mem` の実効アドレス (セグメントの基底を足す前) を `dst` へ書く @test(every_kind_of_instruction_runs_the_same_as_the_reference)
/// - 変える: e.code, e.max_temp, e.next_temp, e.shadow
pub(super) fn lea(e: &mut Emit, dst: RegRef, mem: MemRef) {
    e.offset(mem, false);
    let value = e.keep();
    e.set_part(dst, value);
    e.commit();
}

/// # 契約
/// - 後: XCHG の作用を書く: `a` と `b` の値を入れ替える @test(every_kind_of_instruction_runs_the_same_as_the_reference)
/// - 変える: e.code, e.depth, e.max_temp, e.next_temp, e.shadow
///
/// 篩型で絞らない: 整数はどの値でも (命令を書くだけ)
#[flux_rs::spec(fn(&mut Emit, u32, Width, Place, RegRef) -> ())]
pub(super) fn xchg(e: &mut Emit, eip: u32, width: Width, a: Place, b: RegRef) {
    let value = e.read(width, a, eip);
    e.old_part(b);
    let other = e.keep();
    e.set_part(b, value);
    e.write(width, a, other, eip);
    e.commit();
}

/// # 契約
/// - 後: 単項演算 `op` (INC・DEC・NOT・NEG) の作用を書く (INC・DEC は CF を変えない、NOT はフラグを変えない) @test(every_kind_of_instruction_runs_the_same_as_the_reference)
/// - 変える: e.code, e.depth, e.max_temp, e.next_temp, e.shadow
///
/// 篩型で絞らない: 整数はどの値でも (命令を書くだけ)
#[flux_rs::spec(fn(&mut Emit, u32, Unary, Width, Place) -> ())]
pub(super) fn unary(e: &mut Emit, eip: u32, op: Unary, width: Width, dst: Place) {
    let a = e.read(width, dst, eip);
    match op {
        Unary::Not => {
            e.get(a);
            e.op(Instruction::I32Const(-1));
            e.op(Instruction::I32Xor);
            e.konst(width.mask());
            e.op(Instruction::I32And);
            let result = e.keep();
            e.write(width, dst, result, eip);
        }
        Unary::Inc | Unary::Dec | Unary::Neg => {
            e.width(width);
            e.get(a);
            let changed = e.changed(match op {
                Unary::Inc => Import::Inc,
                Unary::Dec => Import::Dec,
                Unary::Neg | Unary::Not => Import::Neg,
            });
            e.write(width, dst, changed.result, eip);
            e.apply(changed.mask, changed.value);
        }
    }
    e.commit();
}

/// # 契約
/// - 後: MUL・IMUL・DIV・IDIV (一つの相手) の作用を書く: 割り算の誤りは #DE のトラップで抜ける @test(every_kind_of_instruction_runs_the_same_as_the_reference)
/// - 変える: e.code, e.depth, e.max_temp, e.next_temp, e.shadow
///
/// 篩型で絞らない: 整数はどの値でも (命令を書くだけ)
#[flux_rs::spec(fn(&mut Emit, u32, MulDiv, Width, Place) -> ())]
pub(super) fn mul_div(e: &mut Emit, eip: u32, op: MulDiv, width: Width, src: Place) {
    let value = e.read(width, src, eip);
    let (low, high) = (RegRef::accumulator(width), RegRef::accumulator_high(width));
    e.op(Instruction::I32Const(muldiv_code(op)));
    e.width(width);
    e.old_part(low);
    e.old_part(high);
    e.get(value);
    e.call(Import::MulDiv);
    let (flag_value, flag_mask, high_value, low_value) = (e.keep(), e.keep(), e.keep(), e.keep());
    let status = e.keep();
    if matches!(op, MulDiv::Div | MulDiv::Idiv) {
        e.get(status);
        e.open_if();
        // 割り算の誤り: 種類は status の番号 (1: 0 で割った、2: 商が収まらない)。
        e.konst(0);
        e.op(Instruction::I32Const(DIVIDE_KIND));
        e.op(Instruction::I32Store(crate::emit::at(crate::abi::TRAP_KIND, 2)));
        e.konst(0);
        e.get(status);
        e.op(Instruction::I32Store(crate::emit::at(crate::abi::TRAP_VALUE, 2)));
        e.exit(Code::Trap, eip);
        e.close();
    }
    e.set_part(low, low_value);
    e.set_part(high, high_value);
    e.apply(flag_mask, flag_value);
    e.commit();
}

/// # 契約
/// - 後: 二つか三つの相手の IMUL の作用を書く (結果は幅に切る) @test(every_kind_of_instruction_runs_the_same_as_the_reference)
/// - 変える: e.code, e.depth, e.max_temp, e.next_temp, e.shadow
///
/// 篩型で絞らない: 整数はどの値でも (命令を書くだけ)
#[flux_rs::spec(fn(&mut Emit, u32, Width, RegRef, Place, Option<u32>) -> ())]
pub(super) fn imul(e: &mut Emit, eip: u32, width: Width, dst: RegRef, a: Place, b: Option<u32>) {
    let a = e.read(width, a, eip);
    e.width(width);
    e.get(a);
    match b {
        Some(imm) => e.konst(imm),
        None => e.old_part(dst),
    }
    let changed = e.changed(Import::ImulTruncating);
    e.set_part(dst, changed.result);
    e.apply(changed.mask, changed.value);
    e.commit();
}

/// # 契約
/// - 後: シフト・回転 `op` の作用を書く: 回数 0 ならフラグも値も変えない @test(every_kind_of_instruction_runs_the_same_as_the_reference)
/// - 変える: e.code, e.depth, e.max_temp, e.next_temp, e.shadow
///
/// 篩型で絞らない: 整数はどの値でも (命令を書くだけ)
#[flux_rs::spec(fn(&mut Emit, u32, Shift, Width, Place, Count) -> ())]
pub(super) fn shift(e: &mut Emit, eip: u32, op: Shift, width: Width, dst: Place, count: Count) {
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
/// - 変える: e.code, e.depth, e.max_temp, e.next_temp, e.shadow
///
/// 篩型で絞らない: 整数はどの値でも (命令を書くだけ)
#[flux_rs::spec(fn(&mut Emit, u32, bool, Width, Place, RegRef, Count) -> ())]
pub(super) fn double_shift(e: &mut Emit, eip: u32, left: bool, width: Width, dst: Place, src: RegRef, count: Count) {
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
/// - 変える: e.code, e.depth, e.max_temp, e.next_temp, e.shadow
///
/// 篩型で絞らない: 整数はどの値でも (命令を書くだけ)
#[flux_rs::spec(fn(&mut Emit, u32, bool, Width, RegRef, Place) -> ())]
pub(super) fn bit_scan(e: &mut Emit, eip: u32, reverse: bool, width: Width, dst: RegRef, src: Place) {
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
/// - 変える: e.code, e.max_temp, e.next_temp, e.shadow
pub(super) fn bswap(e: &mut Emit, reg: Reg) {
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

/// # 契約
/// - 後: XADD の作用を書く: 和を `dst` へ、`dst` の元の値を `src` へ書く @test(every_kind_of_instruction_runs_the_same_as_the_reference)
/// - 変える: e.code, e.depth, e.max_temp, e.next_temp, e.shadow
///
/// 篩型で絞らない: 整数はどの値でも (命令を書くだけ)
#[flux_rs::spec(fn(&mut Emit, u32, Width, Place, RegRef) -> ())]
pub(super) fn xadd(e: &mut Emit, eip: u32, width: Width, dst: Place, src: RegRef) {
    let a = e.read(width, dst, eip);
    e.width(width);
    e.get(a);
    e.old_part(src);
    e.konst(0);
    let changed = e.changed(Import::Add);
    e.set_part(src, a);
    e.write(width, dst, changed.result, eip);
    e.apply(changed.mask, changed.value);
    e.commit();
}

/// # 契約
/// - 後: CMPXCHG の作用を書く: 累算器と `dst` が等しければ `src` を `dst` へ、違えば `dst` を累算器へ書き、比較のフラグを入れる @test(every_kind_of_instruction_runs_the_same_as_the_reference)
/// - 変える: e.code, e.depth, e.max_temp, e.next_temp, e.shadow
///
/// 篩型で絞らない: 整数はどの値でも (命令を書くだけ)
#[flux_rs::spec(fn(&mut Emit, u32, Width, Place, RegRef) -> ())]
pub(super) fn cmpxchg(e: &mut Emit, eip: u32, width: Width, dst: Place, src: RegRef) {
    let acc = RegRef::accumulator(width);
    e.old_part(acc);
    let expected = e.keep();
    let found = e.read(width, dst, eip);
    e.width(width);
    e.get(expected);
    e.get(found);
    e.konst(0);
    let changed = e.changed(Import::Sub);
    // 一致すれば src を、しなければ読んだ値をそのまま書き戻す (どちらも一度だけ書く)。
    e.old_part(src);
    e.get(found);
    e.get(expected);
    e.get(found);
    e.op(Instruction::I32Eq);
    e.op(Instruction::Select);
    let written = e.keep();
    e.get(expected);
    e.get(found);
    e.op(Instruction::I32Ne);
    let differ = e.keep();
    e.set_part_when(differ, acc, found);
    e.write(width, dst, written, eip);
    e.apply(changed.mask, changed.value);
    e.commit();
}

/// # 契約
/// - 後: SETcc の作用を書く: 条件が成り立てば 1、でなければ 0 を `dst` へ書く @test(every_kind_of_instruction_runs_the_same_as_the_reference)
/// - 変える: e.code, e.depth, e.max_temp, e.next_temp, e.shadow
///
/// 篩型で絞らない: 整数はどの値でも (命令を書くだけ)
#[flux_rs::spec(fn(&mut Emit, u32, Cond, Place) -> ())]
pub(super) fn setcc(e: &mut Emit, eip: u32, cond: Cond, dst: Place) {
    let holds = e.cond(cond);
    e.write(Width::W8, dst, holds, eip);
    e.commit();
}

/// # 契約
/// - 後: CMOVcc の作用を書く: 相手を読み、条件が成り立つときだけ `dst` へ書く @test(every_kind_of_instruction_runs_the_same_as_the_reference)
/// - 変える: e.code, e.depth, e.max_temp, e.next_temp, e.shadow
///
/// 篩型で絞らない: 整数はどの値でも (命令を書くだけ)
#[flux_rs::spec(fn(&mut Emit, u32, Cond, Width, RegRef, Place) -> ())]
pub(super) fn cmov(e: &mut Emit, eip: u32, cond: Cond, width: Width, dst: RegRef, src: Place) {
    let value = e.read(width, src, eip);
    let holds = e.cond(cond);
    e.set_part_when(holds, dst, value);
    e.commit();
}

/// # 契約
/// - 後: BT・BTS・BTR・BTC の作用を書く: CF に選んだビットを入れ、書き換える形なら書き換えた値を書く。メモリが相手でレジスタのビット番号なら、符号つきの番号が指す語を読む @test(every_kind_of_instruction_runs_the_same_as_the_reference)
/// - 変える: e.code, e.depth, e.max_temp, e.next_temp, e.shadow
///
/// 篩型で絞らない: 整数はどの値でも (命令を書くだけ)
#[flux_rs::spec(fn(&mut Emit, u32, BitOp, Width, Place, BitIndex) -> ())]
pub(super) fn bit(e: &mut Emit, eip: u32, op: BitOp, width: Width, base: Place, index: BitIndex) {
    let bits = width.bits();
    // ビット番号 (幅で割った余り) と、読む場所。
    let (number, base) = match (index, base) {
        (BitIndex::Imm(imm), base) => {
            e.konst(u32::from(imm) & bits.wrapping_sub(1));
            (e.keep(), base)
        }
        (BitIndex::Reg(reg), Place::Reg(_)) => {
            e.old_part(reg);
            e.konst(bits.wrapping_sub(1));
            e.op(Instruction::I32And);
            (e.keep(), base)
        }
        (BitIndex::Reg(reg), Place::Mem(mem)) => {
            // メモリが相手なら、符号つきのビット番号が指す語まで進む。
            e.old_part(reg);
            match width {
                Width::W8 => e.op(Instruction::I32Extend8S),
                Width::W16 => e.op(Instruction::I32Extend16S),
                Width::W32 => {}
            }
            let index = e.keep();
            let addr = e.address(mem, false);
            e.get(addr);
            e.get(index);
            e.konst(bits.trailing_zeros());
            e.op(Instruction::I32ShrS);
            e.konst(width.bytes());
            e.op(Instruction::I32Mul);
            e.op(Instruction::I32Add);
            // 16 ビットの番地なら、進んだ先の実効アドレスも 2^16 で回す (参照実行器と同じく、変位に足してから回す)。
            if mem.addr == AddrSize::A16 {
                e.segment(mem.seg);
                e.op(Instruction::I32Sub);
                e.wrap(mem.addr);
                e.segment(mem.seg);
                e.op(Instruction::I32Add);
            }
            e.set(addr);
            e.get(index);
            e.konst(bits.wrapping_sub(1));
            e.op(Instruction::I32And);
            let number = e.keep();
            let value = e.load(width, addr, eip);
            bit_finish(e, eip, op, width, Target2::Addr(addr), value, number);
            return;
        }
    };
    let value = e.read(width, base, eip);
    let target = match base {
        Place::Reg(reg) => Target2::Reg(reg),
        Place::Mem(mem) => {
            let addr = e.address(mem, false);
            Target2::Addr(addr)
        }
    };
    bit_finish(e, eip, op, width, target, value, number);
}

/// ビット命令の書き先。
enum Target2 {
    Reg(RegRef),
    Addr(Local),
}

/// # 契約
/// - 後: ビット命令の後半を書く: CF を入れ、書き換える形なら `target` へ書く @test(every_kind_of_instruction_runs_the_same_as_the_reference)
/// - 変える: e.code, e.depth, e.max_temp, e.next_temp, e.shadow
///
/// 篩型で絞らない: 整数はどの値でも (命令を書くだけ)
#[flux_rs::spec(fn(&mut Emit, u32, BitOp, Width, Target2, Local, Local) -> ())]
fn bit_finish(e: &mut Emit, eip: u32, op: BitOp, width: Width, target: Target2, value: Local, number: Local) {
    e.konst(1);
    e.get(number);
    e.op(Instruction::I32Shl);
    let mask = e.keep();
    e.get(value);
    e.get(mask);
    e.op(Instruction::I32And);
    e.konst(0);
    e.op(Instruction::I32Ne);
    e.call(Import::BitTest);
    let (flag_value, flag_mask) = (e.keep(), e.keep());
    let changed = match op {
        BitOp::Test => None,
        BitOp::Set | BitOp::Reset | BitOp::Complement => {
            e.get(value);
            e.get(mask);
            match op {
                BitOp::Set => e.op(Instruction::I32Or),
                BitOp::Reset => {
                    e.op(Instruction::I32Const(-1));
                    e.op(Instruction::I32Xor);
                    e.op(Instruction::I32And);
                }
                BitOp::Complement | BitOp::Test => e.op(Instruction::I32Xor),
            }
            Some(e.keep())
        }
    };
    if let Some(result) = changed {
        match target {
            Target2::Reg(reg) => e.set_part(reg, result),
            Target2::Addr(addr) => e.store(width, addr, result, eip),
        }
    }
    e.apply(flag_mask, flag_value);
    e.commit();
}
