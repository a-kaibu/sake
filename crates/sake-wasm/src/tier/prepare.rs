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
    if passes.simplify && passes.dedupe_loads {
        let effects = lifted.effects.len();
        let first = meter.enter(Frame::Phase(Phase::Simplify));
        let pass = sake_ssa::simplify::SimplifyDedupe::new_wellformed(lifted, recycle);
        let open = meter.enter(Frame::Phase(Phase::Dedupe));
        let (pass, refine) = pass.dedupe();
        meter.leave(open);
        let block = if refine {
            let last = meter.enter(Frame::Phase(Phase::Simplify));
            let block = pass.finish();
            meter.leave(last);
            block
        } else {
            pass.finish()
        };
        meter.leave(first);
        let deduped = block.effects.len() < effects;
        return Prepared { block, deduped };
    }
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

#[cfg(test)]
mod tests {
    use sake_harness::Code;
    use sake_meter::recorder::{Clock, NoAllocs, Recorder};
    use sake_meter::{Frame, Phase};
    use sake_meter::profile::Names;

    use super::*;

    struct Ticks;

    impl Clock for Ticks {
        fn now_ns(&mut self) -> u64 {
            0
        }
    }

    fn phase_calls(bytes: &[u8], phase: Phase) -> u64 {
        let mut recorder = Recorder::new(Ticks, NoAllocs, None);
        let _prepared = prepare(&mut Code { base: 0x1000, bytes }, 0x1000, None, BlockLimit::MAX, &mut recorder);
        let profile = recorder.finish();
        let wanted = Names::default().label(Frame::Phase(phase));
        profile.rows.iter().filter(|row| row.stack.last() == Some(&wanted)).map(|row| row.calls).sum()
    }

    #[test]
    fn simplify_is_counted_once_without_a_duplicate_load_and_twice_with_one() {
        let alu = [0x01, 0xC8];
        assert_eq!((phase_calls(&alu, Phase::Simplify), phase_calls(&alu, Phase::Dedupe)), (1, 1));
        let repeated = [0x8B, 0x45, 0x04, 0x8B, 0x45, 0x04];
        assert_eq!((phase_calls(&repeated, Phase::Simplify), phase_calls(&repeated, Phase::Dedupe)), (2, 1));
    }

    #[test]
    fn node_storage_is_reused_between_preparations() {
        let bytes = [0x01, 0xC8, 0x01, 0xC8];
        let mut recycle = Vec::new();
        let mut meter = sake_meter::Off;
        let _first = prepare_recycling(&mut Code { base: 0x1000, bytes: &bytes }, 0x1000, None, Passes::default(), BlockLimit::MAX, &mut meter, &mut recycle);
        assert_ne!(recycle.capacity(), 0);
        let storage = recycle.as_ptr();
        let _second = prepare_recycling(&mut Code { base: 0x1000, bytes: &bytes }, 0x1000, None, Passes::default(), BlockLimit::MAX, &mut meter, &mut recycle);
        assert_eq!(recycle.as_ptr(), storage);
    }
}
