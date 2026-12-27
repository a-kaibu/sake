//! ビット検査の命令。

use sake_cpu::inst::{AddrSize, BitIndex, BitOp, Place};
use sake_cpu::{RegRef, Width};
use wasm_encoder::Instruction;
use crate::abi::Import;
use crate::emit::{Emit, Local};

/// # 契約
/// - 後: BT・BTS・BTR・BTC の作用を書く: CF に選んだビットを入れ、書き換える形なら書き換えた値を書く。メモリが相手でレジスタのビット番号なら、符号つきの番号が指す語を読む @test(every_kind_of_instruction_runs_the_same_as_the_reference)
#[flux_rs::spec(fn(&mut Emit, u32, BitOp, Width, Place, BitIndex) -> ())]
pub(in crate::emit::ops) fn bit(e: &mut Emit, eip: u32, op: BitOp, width: Width, base: Place, index: BitIndex) {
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
pub(super) enum Target2 {
    Reg(RegRef),
    Addr(Local),
}

/// # 契約
/// - 後: ビット命令の後半を書く: CF を入れ、書き換える形なら `target` へ書く @test(every_kind_of_instruction_runs_the_same_as_the_reference)
#[flux_rs::spec(fn(&mut Emit, u32, BitOp, Width, Target2, Local, Local) -> ())]
pub(super) fn bit_finish(e: &mut Emit, eip: u32, op: BitOp, width: Width, target: Target2, value: Local, number: Local) {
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
