//! ブロックの切り出し: 命令を順に読み、制御が移る命令・境界の手前・上限で区切る。

use sake_cpu::exec::{Bus, Gate, fetch_decode};
use sake_cpu::exec::BlockLimit;
use sake_cpu::inst::{Inst, Op, SelectorMove, StackOp};
use sake_cpu::segment::Empty;
use sake_ssa::support::{Support, support};

use crate::emit::{self, TargetProfile};
use crate::head::Head;

/// 翻訳したブロック。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Block {
    /// 最初の命令のアドレス。
    pub start: u32,
    /// ブロックの後の EIP (最後の命令が制御を移さないとき)。
    pub end: u32,
    /// 命令の数。
    pub insts: usize,
    /// 命令が占めるバイト数 (書き換えの検出の範囲)。
    pub bytes: u32,
    /// `bytes` の外の、挟んだ呼び出し先の範囲 (書き換えの検出に足す)。
    pub callees: Vec<crate::abi::Span>,
    /// module。
    pub wasm: Vec<u8>,
    /// 領域にまとめたブロックの先頭 (入口を除く)。まとめていなければ空。
    pub joined: Vec<u32>,
    /// 呼び出しの前後に写す状態の範囲 ([`crate::abi::Sync::of`]: 最適化の段の SSE・x87 の作用がある)。baseline のブロックは
    /// SSE と x87 の命令を参照実行器に任せるので整数の部分だけ。
    pub sync: crate::abi::Sync,
}

/// 制御を移す、フラグの TF を変えうる、または参照実行器に任せる (x87・SSE) 命令。ブロックの最後に置く。
const fn ends_block(op: Op) -> bool {
    match op {
        Op::Call { .. } | Op::Jmp { .. } | Op::Jcc { .. } | Op::Loop { .. } | Op::Ret { .. } | Op::Stack(StackOp::Popf { .. }) | Op::Trap(_) | Op::Into | Op::X87(_) | Op::Sse(_) | Op::Mmx(_) | Op::Cmpxchg8b { .. } | Op::Cpuid | Op::Rdtsc => true,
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
        | Op::Setcc { .. }
        | Op::Cmov { .. }
        | Op::Stack(
            StackOp::Push { .. }
            | StackOp::Pop { .. }
            | StackOp::Pushad { .. }
            | StackOp::Popad { .. }
            | StackOp::Pushf { .. },
        )
        | Op::Lahf
        | Op::Sahf
        | Op::Flag(_)
        | Op::Extend { .. }
        | Op::SignSplit { .. }
        | Op::Xlat { .. }
        | Op::Leave
        | Op::Str { .. }
        | Op::Nop => false,
        // (セレクタは参照実行器の状態にある)
        Op::Selector(SelectorMove::Store { .. } | SelectorMove::Load { .. }) => matches!(support(op), Support::Stops(_)),
    }
}

/// `eip` からのブロック (どの段の区切りでも) に、空のセグメント `empty` を選ぶ接頭辞の付いた命令があるか。翻訳した
/// コードはセグメントが空かを調べないので、あれば翻訳せずに参照実行器に任せる。空のセグメントが無ければ何も読まない。
///
/// # 契約
/// - 後: `eip` から、分岐・どの段でもブロックの最後になる命令・読めない命令・境界・`limit` 個まで調べ、空のセグメントを選ぶ命令があれば `true` @test(an_access_through_an_empty_segment_faults_in_every_tier)
#[flux_rs::spec(fn<B>(&mut B, u32, Option<Gate>, Empty, BlockLimit) -> bool)]
pub(crate) fn touches_empty<B: Bus>(bus: &mut B, eip: u32, gate: Option<Gate>, empty: Empty, limit: BlockLimit) -> bool {
    if !empty.any() {
        return false;
    }
    let mut at = eip;
    let mut count = 0usize;
    while !limit.reached(count) && (count == 0 || !gate.is_some_and(|gate| gate.contains(at))) {
        let Ok(inst) = fetch_decode(bus, at) else { return false };
        if empty.hit(inst.seg) {
            return true;
        }
        if ends_block(inst.op) && support(inst.op) != Support::Body {
            return false;
        }
        at = at.wrapping_add(u32::from(inst.len));
        count = count.saturating_add(1);
    }
    false
}

/// `eip` から始まるブロックを翻訳する。最初の命令を読めない・解読できないなら `None`
/// (その命令は参照実行器が実行し、止まる理由を出す)。
///
/// # 契約
/// - 拒む: 最初の命令を読めないか解読できなければ `None` (その命令は参照実行器が実行し、止まる理由を出す)
/// - 後: `eip` からの、読めない命令・境界 `gate` (最初を除く) の前、ends_block の命令の後、または block_limit 個までのブロックと、その baseline の module @test(every_kind_of_instruction_runs_the_same_as_the_reference) @test(a_gate_stops_chained_blocks)
/// - 順序: 命令のバイトを `eip` から順に読む @test(every_run_matches_the_reference_from_cold_to_optimized)
#[flux_rs::spec(fn<B>(&mut B, u32, Option<Gate>, TargetProfile, &Head) -> Option<Block>)]
pub fn translate<B: Bus>(bus: &mut B, eip: u32, gate: Option<Gate>, profile: TargetProfile, head: &Head) -> Option<Block> {
    let mut insts: Vec<(u32, Inst)> = Vec::new();
    let mut at = eip;
    let mut bytes = 0u32;
    loop {
        if !insts.is_empty() && gate.is_some_and(|gate| gate.contains(at)) {
            break;
        }
        let Ok(inst) = fetch_decode(bus, at) else { break };
        insts.push((at, inst));
        bytes = bytes.saturating_add(u32::from(inst.len));
        at = at.wrapping_add(u32::from(inst.len));
        if ends_block(inst.op) || profile.block_limit.reached(insts.len()) {
            break;
        }
    }
    if insts.is_empty() {
        return None;
    }
    Some(Block { start: eip, end: at, insts: insts.len(), bytes, callees: Vec::new(), wasm: emit::module(head, &insts, at), joined: Vec::new(), sync: crate::abi::Sync::INTEGER })
}
