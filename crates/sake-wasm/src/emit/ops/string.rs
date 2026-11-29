//! 文字列の命令 (REP つきを含む)。

use sake_cpu::inst::{Rep, Seg, StrOp};
use sake_cpu::{Flags, Reg, RegRef, Width};
use wasm_encoder::{BlockType, Instruction};

use crate::abi::{Code, Import};
use crate::emit::Emit;

/// 文字列命令。繰り返しの一回が命令一つで、回ごとに実行量を確かめる。
///
/// # 契約
/// - 前: `next` は文字列命令の次の命令のアドレス @caller
/// - 後: 文字列命令 `op` の作用を書く。繰り返しの一回が命令一つで、回ごとに実行量と書き換えを確かめ、REP で ECX が 0 なら何もしない @test(every_kind_of_instruction_runs_the_same_as_the_reference)
/// - 変える: e.code, e.depth, e.max_temp, e.next_temp, e.shadow
pub(super) fn string(e: &mut Emit, eip: u32, next: u32, op: StrOp, width: Width, rep: Rep, seg: Seg) {
    let repeated = rep != Rep::None;
    let acc = RegRef::accumulator(width);
    let (uses_esi, uses_edi) = op.pointers();
    e.op(Instruction::Loop(BlockType::Empty));
    e.depth = e.depth.saturating_add(1);
    let again = e.depth;
    if repeated {
        // ECX が 0 なら、何もせずに命令一つを終える。
        e.old_reg(Reg::Ecx);
        e.op(Instruction::I32Eqz);
        e.open_if();
        e.commit();
        e.exit(Code::Next, next);
        e.close();
    }
    // 向き: DF が立っていれば下向き。
    e.konst(width.bytes().wrapping_neg());
    e.konst(width.bytes());
    e.old_flag(Flags::DF);
    e.op(Instruction::Select);
    let step = e.keep();
    e.old_reg(Reg::Esi);
    let esi = e.keep();
    e.old_reg(Reg::Edi);
    let edi = e.keep();
    e.segment(seg);
    e.get(esi);
    e.op(Instruction::I32Add);
    let source = e.keep();
    match op {
        StrOp::Movs => {
            let value = e.load(width, source, eip);
            e.store(width, edi, value, eip);
        }
        StrOp::Stos => {
            e.old_part(acc);
            let value = e.keep();
            e.store(width, edi, value, eip);
        }
        StrOp::Lods => {
            let value = e.load(width, source, eip);
            e.set_part(acc, value);
        }
        StrOp::Cmps | StrOp::Scas => {
            let (a, b) = if op == StrOp::Cmps {
                let a = e.load(width, source, eip);
                (a, e.load(width, edi, eip))
            } else {
                e.old_part(acc);
                let a = e.keep();
                (a, e.load(width, edi, eip))
            };
            e.width(width);
            e.get(a);
            e.get(b);
            e.konst(0);
            let changed = e.changed(Import::Sub);
            e.apply(changed.mask, changed.value);
        }
    }
    for (used, reg, at) in [(uses_esi, Reg::Esi, esi), (uses_edi, Reg::Edi, edi)] {
        if used {
            e.get(at);
            e.get(step);
            e.op(Instruction::I32Add);
            let moved = e.keep();
            e.set_reg(reg, moved);
        }
    }
    if !repeated {
        e.commit();
        e.op(Instruction::End);
        e.depth = e.depth.saturating_sub(1);
        return;
    }
    // 続けるか: ECX が 0 でなく、比べる命令なら ZF が rep (等しい間) か repne (違う間) に合う。
    e.count_down();
    if let Some(zero) = op.repeat_while(rep) {
        e.next_flags();
        e.konst(Flags::ZF);
        e.op(Instruction::I32And);
        e.konst(0);
        e.op(if zero { Instruction::I32Ne } else { Instruction::I32Eq });
        e.op(Instruction::I32And);
    }
    let more = e.keep();
    e.commit();
    e.get(more);
    e.open_if();
    // 次の回の前に実行量を確かめる。尽きていれば EIP はこの命令のまま抜ける。
    e.op(Instruction::LocalGet(crate::emit::STEPS));
    e.op(Instruction::LocalGet(0));
    e.op(Instruction::I64GeU);
    e.exit_if(Code::Budget, eip);
    // この回が命令のバイトを書き換えていたら、この命令から翻訳し直す。
    e.rewritten(eip);
    e.op(Instruction::Br(e.depth.saturating_sub(again)));
    e.close();
    e.op(Instruction::End);
    e.depth = e.depth.saturating_sub(1);
}
