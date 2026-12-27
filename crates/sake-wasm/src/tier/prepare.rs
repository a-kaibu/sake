//! 持ち上げて最適化し、書き出す前の形を作る。

use sake_cpu::exec::{BlockLimit, Bus, Gate};
use sake_meter::{Frame, Meter, Phase};
use sake_ssa::ir::{Block, Effect, Node, NodeOf, Unit, X87Step};
use sake_ssa::isa::{Isa, X86};
use crate::compiler::Passes;

/// 最適化の段へ渡す前の Guest SSA のブロック。
#[derive(Debug)]
pub struct Prepared<M: Isa = X86> {
    /// 持ち上げ、簡約し、重複ロードを除いたブロック。
    pub block: Block<M>,
    /// 重複ロードの削減が読み出しを除いたか (そのときだけ簡約し直した)。
    pub deduped: bool,
}

/// 80 ビットの形でしか計算できない x87 の命令 ([`sake_ssa::ir::Lifted::wide`]) を持つブロックか。
///
/// # 契約
/// - 後: そういう命令の作用が一つでもあれば真 @test(blocks_with_wide_instructions_take_the_extended_form)
pub(crate) fn wide(block: &Block) -> bool {
    block.effects.iter().any(|effect| matches!(effect, Effect::X87(X87Step { op: Unit::X87(lifted), .. }) if lifted.wide()))
}

/// `eip` から持ち上げ、簡約と重複ロードの削減をする (段ごとに計測器の枠に入る)。実行の統括と、生成した
/// 命令を数える sake-bench が同じ道を通る。
///
/// # 契約
/// - 後: `eip` から持ち上げ、簡約し、重複ロードを除いたブロック。読み出しを除いたときだけ簡約し直し、`deduped` が真になる。段ごとに計測器の枠に入る @test(optimized_blocks_run_the_same_as_the_reference)
#[flux_rs::spec(fn<B, R>(&mut B, u32, Option<Gate>, BlockLimit, &mut R) -> Prepared)]
pub fn prepare<B: Bus, R: Meter + ?Sized>(bus: &mut B, eip: u32, gate: Option<Gate>, limit: BlockLimit, meter: &mut R) -> Prepared {
    prepare_with(bus, eip, gate, Passes::default(), limit, meter)
}

/// 実行時の命令読み出しで持ち上げ、選んだ最適化を順に行う。各段で計測器の枠に入る。
#[flux_rs::spec(fn<B, R>(&mut B, u32, Option<Gate>, Passes, BlockLimit, &mut R) -> Prepared)]
pub(crate) fn prepare_with<B: Bus, R: Meter + ?Sized>(bus: &mut B, eip: u32, gate: Option<Gate>, passes: Passes, limit: BlockLimit, meter: &mut R) -> Prepared {
    let open = meter.enter(Frame::Phase(Phase::Lift));
    let lifted = sake_ssa::lift::lift(bus, eip, gate, limit);
    meter.leave(open);
    optimize(lifted, passes, meter)
}

/// 同じ領域内の次の持ち上げに、空の節の領域だけを使い回す。
#[flux_rs::spec(fn<B, R>(&mut B, u32, Option<Gate>, Passes, BlockLimit, &mut R, &mut Vec<Node>) -> Prepared)]
pub(crate) fn prepare_recycling<B: Bus, R: Meter + ?Sized>(bus: &mut B, eip: u32, gate: Option<Gate>, passes: Passes, limit: BlockLimit, meter: &mut R, recycle: &mut Vec<Node>) -> Prepared {
    let open = meter.enter(Frame::Phase(Phase::Lift));
    let lifted = sake_ssa::lift::lift_recycling(bus, eip, gate, limit, core::mem::take(recycle));
    meter.leave(open);
    optimize_recycling(lifted, passes, meter, Some(recycle))
}

/// 選んだ簡約と重複ロードの除去を順に行う。除いたときだけ deduped を立て、簡約が有効なら再び簡約する。
pub(crate) fn optimize<M: Isa, R: Meter + ?Sized>(lifted: Block<M>, passes: Passes, meter: &mut R) -> Prepared<M> {
    optimize_recycling(lifted, passes, meter, None)
}

pub(super) fn optimize_recycling<M: Isa, R: Meter + ?Sized>(lifted: Block<M>, passes: Passes, meter: &mut R, recycle: Option<&mut Vec<NodeOf<M>>>) -> Prepared<M> {
    let simplify = |block: Block<M>, meter: &mut R, recycle: Option<&mut Vec<NodeOf<M>>>| {
        if !passes.simplify {
            return block;
        }
        let open = meter.enter(Frame::Phase(Phase::Simplify));
        let simple = sake_ssa::simplify::simplify_owned_recycling(block, recycle);
        meter.leave(open);
        simple
    };
    let simple = simplify(lifted, meter, recycle);
    if !passes.dedupe_loads {
        return Prepared { block: simple, deduped: false };
    }
    let open = meter.enter(Frame::Phase(Phase::Dedupe));
    let deduped = sake_ssa::dedupe::dedupe_loads_changed(&simple);
    meter.leave(open);
    // 除いた読み出しが無ければ、簡約し直さず、無変更のブロックも複製しない。
    match deduped {
        Some(block) => Prepared { block: simplify(block, meter, None), deduped: true },
        None => Prepared { block: simple, deduped: false },
    }
}
