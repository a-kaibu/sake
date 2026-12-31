//! 命令の並びを一つのブロックにする入口と、歩き方。

use alloc::vec::Vec;
use sake_cpu::decode::decode;
use sake_cpu::exec::{BlockLimit, Bus, Gate, fetch_decode};
use sake_cpu::inst::Inst;
use crate::build::Builder;
use crate::ir::{Block, Input, Node, Stop};
use super::{Extent, Lifter, Reach, Regs};

/// `start` からのブロックを作る。命令は `bus` から読む (読めない命令の前で終わる)。`gate` の範囲に
/// ある命令 (最初の命令を除く) の前と、命令を `limit` 個入れた後でも終わる。
///
/// # 契約
/// - 後: `start` からの命令を、上限 `limit` 個まで、読めないか持ち上げない命令の前、`gate` の範囲の命令 (最初を除く) の前、または分岐の後まで写したブロック。約束 (Block::well_formed) が成り立つ @test(lifted_blocks_and_their_rewrites_match_the_reference) @test(every_unlifted_kind_ends_the_block_before_it) @test(a_block_stops_before_an_unreadable_instruction)
/// - 順序: 命令のバイトを start から順に読む @test(lifted_blocks_and_their_rewrites_match_the_reference)
#[flux_rs::spec(fn<B>(&mut B, u32, Option<Gate>, BlockLimit) -> Block)]
pub fn lift<B: Bus>(bus: &mut B, start: u32, gate: Option<Gate>, limit: BlockLimit) -> Block {
    lift_recycling(bus, start, gate, limit, Vec::new())
}

/// `lift` と同じブロック。既存の節の確保領域を空にして使い回す。
/// # 契約
/// - 後: 領域の以前の内容によらず `lift` と同じ結果 @test(recycled_nodes_do_not_change_lift_or_simplify)
#[flux_rs::spec(fn<B>(&mut B, u32, Option<Gate>, BlockLimit, Vec<Node>) -> Block)]
pub fn lift_recycling<B: Bus>(bus: &mut B, start: u32, gate: Option<Gate>, limit: BlockLimit, nodes: Vec<Node>) -> Block {
    lift_with(start, gate, limit, nodes, |eip| fetch_decode(bus, eip).ok())
}

/// メモリや実行器のない入力。先頭を `start` に置いた連続する命令バイトだけを読む。
///
/// # 契約
/// - 後: [`lift`] と同じ区切り・命令の意味。番地は 32 ビットで巡回し、入力の末尾を越える命令の前で止まる @test(byte_input_matches_the_lift_from_memory) @test(the_compiler_respects_gate_limit_and_wrapping_addresses)
#[must_use]
pub fn lift_bytes(start: u32, bytes: &[u8], gate: Option<Gate>, limit: BlockLimit) -> Block {
    lift_with(start, gate, limit, Vec::new(), |eip| {
        let offset = usize::try_from(eip.wrapping_sub(start)).ok()?;
        decode(bytes.get(offset..)?, eip).ok()
    })
}

/// 上限 `limit`、境界、解読、持ち上げ、分岐の順で終端を判定し、命令ごとに statepoint を残す。
pub(super) fn lift_with<F: FnMut(u32) -> Option<Inst>>(start: u32, gate: Option<Gate>, limit: BlockLimit, mut nodes: Vec<Node>, mut fetch: F) -> Block {
    nodes.clear();
    let mut b = Builder { nodes, ..Builder::default() };
    let (regs, flags) = b.entry();
    let fs = b.push(Node::Input(Input::FsBase));
    let gs = b.push(Node::Input(Input::GsBase));
    let rep = crate::flags::Rep::Value(flags);
    let mut lifter = Lifter { b, now: Regs { regs }, rep, env: flags, carry: crate::flags::Carry::Value(flags), fs, gs, steps: Vec::new() };
    let mut extent = Extent::default();
    let (end, stop) = walk(start, gate, limit, |eip| {
        let inst = fetch(eip).ok_or(Stop::Undecodable)?;
        let next = eip.wrapping_add(u32::from(inst.len));
        let reach = extent.take(inst.op);
        if let Reach::Before(stop) = reach {
            return Err(stop);
        }
        if !lifter.instruction(inst.op, inst.atomicity, inst.len, next) {
            return Err(Stop::Unlifted);
        }
        Ok((next, reach == Reach::Last))
    });
    Block { start, end, nodes: lifter.b.nodes, effects: lifter.b.effects, steps: lifter.steps, stop }
}

/// `start` から命令を順に `take` へ渡し、終わった番地と理由を返す。`take` は番地の命令を足し、次の番地と、そこで
/// 終わる命令 (分岐など) かを返す。足せなければ理由を返す。
///
/// # 契約
/// - 前: `take` は足せない命令では何も足さない @caller
/// - 後: 上限 `limit` の命令の数、二つ目からの命令の `gate` の入口、`take` が断った理由の順に確かめて、足した命令の次の番地と理由 @test(a_long_run_stops_at_the_limit) @test(lifted_blocks_and_their_rewrites_match_the_reference) @test(x64_blocks_and_their_rewrites_match_the_reference)
pub(crate) fn walk<A: Copy + Ord, F: FnMut(A) -> Result<(A, bool), Stop>>(start: A, gate: Option<Gate<A>>, limit: BlockLimit, mut take: F) -> (A, Stop) {
    let (mut at, mut count) = (start, 0usize);
    loop {
        if limit.reached(count) {
            return (at, Stop::Limit);
        }
        if count > 0 && gate.is_some_and(|gate| gate.contains(at)) {
            return (at, Stop::Gate);
        }
        match take(at) {
            Ok((next, last)) => {
                at = next;
                if last {
                    return (at, Stop::Branch);
                }
            }
            Err(stop) => return (at, stop),
        }
        count = count.saturating_add(1);
    }
}
