//! 一つの番地からの翻訳と、解釈での実行。

use sake_guestmem::WidePage;
use sake_isa::{Addr64, Bus};
use sake_meter::jit::Stats;
use sake_meter::{Frame, Meter, Phase};
use sake_ssa::Rounding;
use sake_ssa::ir::Block;
use sake_ssa::isa::Word;
use sake_ssa::lift::{Ending, Reach};
use crate::wide::head::Head;
use crate::abi::Span;
use crate::compiler::Passes;
use crate::region::{Regions, Seen, Selection, loop_selection};
use super::{Arch, Bounds, Content, Form, Shape};

/// 番地 `start` から翻訳する。
///
/// # 契約
/// - 拒む: 持ち上げる命令が無いか、module を作れなければ `None`
/// - 後: `start` からのブロック (まとめるなら `start` の領域のブロックの全て) を持ち上げて最適化した module と、一番低い先頭から一番遠い終わりまでの範囲。段ごとに計測器の枠に入り、重複ロードを除いたブロックごとに `stats.deduped` を一つ足す @test(x64_runs_match_the_reference_at_every_budget) @test(a_wide_loop_of_many_blocks_is_one_module)
pub(super) fn compile<I: Arch, B: Bus<Addr64>, R: Meter + ?Sized>(bus: &mut B, start: Addr64, shape: Shape, head: &Head, seen: &Seen<Addr64>, stats: &mut Stats, meter: &mut R) -> Option<Content> {
    let Shape { gate, limit, rounding, regions, memory_path } = shape;
    let Selection { starts, continuation, guards, inlined: _ } = match regions {
        Regions::Single => Selection::single(start),
        Regions::Joined => loop_selection::<Addr64, WidePage, _>(start, gate, seen, |at| Some(I::outline(bus, at, gate, limit))),
    };
    let mut blocks: Vec<Block<I>> = Vec::with_capacity(starts.len());
    for at in starts {
        let open = meter.enter(Frame::Phase(Phase::Lift));
        let lifted = I::lift(bus, at, gate, limit, rounding);
        meter.leave(open);
        let prepared = crate::tier::optimize(lifted, Passes::default(), meter);
        stats.deduped = stats.deduped.saturating_add(u64::from(prepared.deduped));
        blocks.push(prepared.block);
    }
    let lowest = blocks.iter().map(|block| block.start().long()).min()?;
    let bytes = blocks.iter().map(|block| block.end.long().wrapping_sub(lowest)).max()?;
    let span = Span { start: Addr64::new(lowest), bytes: u32::try_from(bytes).ok()? };
    if rounding == Rounding::Fused {
        stats.fused = stats.fused.saturating_add(sake_num::len64(blocks.len()));
    }
    let open = meter.enter(Frame::Phase(Phase::Emit));
    let wasm = crate::wide::joined(head, &blocks, continuation.as_ref(), &guards, memory_path);
    meter.leave(open);
    let form = match (blocks.iter().any(I::rounds), rounding) {
        (false, _) => Form::Any,
        (true, Rounding::Exact) => Form::Exact,
        (true, Rounding::Rounded | Rounding::Fused) => Form::Rounded,
    };
    Some(Content { entry: start, span, wasm: wasm?, form })
}

/// 参照実行器で走らせたブロックの終わりの分岐。
#[derive(Clone, Copy, Debug)]
pub(super) struct Branched {
    /// ブロックの先頭。
    start: Addr64,
    /// 終わりの分岐の番地。
    branch: Addr64,
}

/// 参照実行器でブロックを終わりの分岐まで走らせて番地 `to` へ移った後、行き先を命令で決めないブロックなら `seen` に覚える。
///
/// ブロックの終わり方は終わりの命令だけで決まるので、終わりの分岐の一命令だけを読む (ブロックの全ては読み直さない)。
///
/// # 契約
/// - 後: ブロックの終わりが間接の呼び出しか分岐で、`to` がブロックの外なら覚える。他は何も変えない @test(a_wide_indirect_call_loop_is_one_module)
pub(super) fn notice<I: Arch, B: Bus<Addr64>>(bus: &mut B, block: Branched, to: Addr64, bounds: Bounds, seen: &mut Seen<Addr64>, most: usize) {
    let last = I::outline(bus, block.branch, bounds.gate, bounds.limit);
    if last.ending == Ending::Elsewhere && !(block.start..last.end).contains(&to) {
        seen.record(block.start, to, most);
    }
}

/// [`interpret`] の止まり方。
pub(super) struct Interpreted<E> {
    /// 止まった理由 (区切りで落ちたなら `None`)。
    pub(super) stopped: Option<E>,
    /// 区切りの終わりの分岐まで実行したなら、その分岐。
    pub(super) branched: Option<Branched>,
}

/// 参照実行器で `first` (今の番地の命令) から、ブロックと同じ区切り ([`Arch::reach`]、境界の手前、`bounds` の命令の数) まで
/// 実行する。止まったなら、その理由。
///
/// # 契約
/// - 前: `first` は今の番地の命令の解読 @caller
/// - 拒む: しない
/// - 後: 参照実行器で、ブロックと同じ区切りまで実行し (最初の命令を持ち上げないなら、それだけを実行する)、完了した命令を `steps` と参照実行器の数と計測器に足し、落ちた理由を一つ数える。止まったならその理由、区切りの終わりの分岐を実行したならその番地 @test(cold_x64_runs_enter_only_where_blocks_start)
#[flux_rs::spec(fn<I, B, R>(&mut I::Cpu, &mut B, I::Inst, Bounds, &mut u64, &mut Stats, &mut R) -> Interpreted<I::Exit>)]
pub(super) fn interpret<I: Arch, B: Bus<Addr64>, R: Meter + ?Sized>(cpu: &mut I::Cpu, bus: &mut B, first: I::Inst, bounds: Bounds, steps: &mut u64, stats: &mut Stats, meter: &mut R) -> Interpreted<I::Exit> {
    let Bounds { gate, budget, limit, why } = bounds;
    stats.fallbacks.add(why);
    let open = meter.enter(Frame::Fallback(why));
    let mut done = 0usize;
    let mut inst = first;
    let start = I::pc(cpu);
    let mut current = start;
    let mut branched = None;
    let stopped = loop {
        let reach = I::reach(inst);
        if done > 0 && matches!(reach, Reach::Before(_)) {
            break None;
        }
        let (completed, stopped) = I::step(cpu, bus, inst);
        *steps = steps.saturating_add(completed);
        stats.interpreted = stats.interpreted.saturating_add(completed);
        R::steps(meter, completed);
        if stopped.is_some() {
            break stopped;
        }
        done = done.saturating_add(1);
        if reach == Reach::Last {
            branched = Some(Branched { start, branch: current });
        }
        let at = I::pc(cpu);
        if reach != Reach::Inside || limit.reached(done) || *steps >= budget || gate.is_some_and(|gate| gate.contains(at)) {
            break None;
        }
        match I::decode(bus, at) {
            Ok(next) => {
                inst = next;
                current = at;
            }
            Err(exit) => break Some(exit),
        }
    };
    meter.leave(open);
    Interpreted { stopped, branched }
}
