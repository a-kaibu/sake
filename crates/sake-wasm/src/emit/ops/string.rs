//! 文字列の命令 (REP つきを含む)。

use sake_cpu::inst::{AddrSize, Rep, Seg, StrOp};
use sake_cpu::{Flags, Reg, RegRef, Width};
use wasm_encoder::{BlockType, Instruction};

use crate::abi::{Code, Import};
use crate::emit::Emit;

mod bulk;

/// 文字列命令の欄 (`Op::Str` と同じ)。
pub(super) struct Str {
    /// 種類。
    pub(super) op: StrOp,
    /// 幅。
    pub(super) width: Width,
    /// 繰り返し。
    pub(super) rep: Rep,
    /// 読む側のセグメント。
    pub(super) seg: Seg,
    /// 番地の幅。
    pub(super) addr: AddrSize,
}

/// 文字列命令。繰り返しの一回が命令一つで、回ごとに実行量を確かめる。REP MOVS・REP STOS は、まとめて進められる回
/// ([`bulk::bulk`]) を先に進め、残りの一回から同じ形で続ける。
///
/// # 契約
/// - 前: `next` は文字列命令の次の命令のアドレス @caller
/// - 後: 文字列命令 `op` の作用を書く。繰り返しの一回が命令一つで、回ごとに実行量と書き換えを確かめ、REP で ECX (16 ビットの番地なら CX、ESI・EDI も SI・DI) が 0 なら何もしない @test(every_kind_of_instruction_runs_the_same_as_the_reference)
/// - 変える: e
///
/// 篩型で絞らない: 整数はどの値でも (命令を書くだけ)
#[flux_rs::spec(fn(&mut Emit, u32, u32, Str) -> ())]
pub(super) fn string(e: &mut Emit, eip: u32, next: u32, inst: Str) {
    let Str { op, width, rep, seg, addr } = inst;
    let repeated = rep != Rep::None;
    let acc = RegRef::accumulator(width);
    let (uses_esi, uses_edi) = op.pointers();
    let (si, di, cx) = (addr.reg(Reg::Esi), addr.reg(Reg::Edi), addr.reg(Reg::Ecx));
    e.op(Instruction::Loop(BlockType::Empty));
    e.depth = e.depth.saturating_add(1);
    let again = e.depth;
    if repeated {
        // ECX (CX) が 0 なら、何もせずに命令一つを終える。
        e.old_part(cx);
        e.op(Instruction::I32Eqz);
        e.open_if();
        e.commit();
        e.exit(Code::Next, next);
        e.close();
        if addr == AddrSize::A32 && matches!(op, StrOp::Movs | StrOp::Stos) {
            bulk::bulk(e, op, width, seg);
        }
    }
    // 向き: DF が立っていれば下向き。
    e.konst(width.bytes().wrapping_neg());
    e.konst(width.bytes());
    e.old_flag(Flags::DF);
    e.op(Instruction::Select);
    let step = e.keep();
    e.old_part(si);
    let esi = e.keep();
    e.old_part(di);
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
    // set_part は部分の幅へ切り詰めるので、16 ビットの番地の SI・DI は 2^16 で回り、上位の 16 ビットは残る。
    for (used, reg, at) in [(uses_esi, si, esi), (uses_edi, di, edi)] {
        if used {
            e.get(at);
            e.get(step);
            e.op(Instruction::I32Add);
            let moved = e.keep();
            e.set_part(reg, moved);
        }
    }
    if !repeated {
        e.commit();
        e.op(Instruction::End);
        e.depth = e.depth.saturating_sub(1);
        return;
    }
    // 続けるか: ECX が 0 でなく、比べる命令なら ZF が rep (等しい間) か repne (違う間) に合う。
    e.count_down(addr);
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
