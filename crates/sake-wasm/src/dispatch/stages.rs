//! 実行の統括 ([`super`]) が使う段: Guest SSA への持ち上げから最適化の段の生成まで、baseline の
//! 翻訳、参照実行器での実行。どれも計測器の枠 ([`Phase`]) の中で行う。

use sake_cpu::Cpu;
use sake_cpu::exec::{Bus, Gate, Ran, completed, fetch_decode, step};
use sake_meter::{Frame, Meter, Phase};

use super::{Backing, Coverage, Fallback, Stats};
use crate::emit::TargetProfile;
use crate::head::{Head, Imports};
use crate::translate::{Block, ends_block, translate};

/// ブロックの module の頭: baseline のブロック (全ての演算の import) と最適化の段のブロック (メモリの
/// 読み書きの import だけ)。
pub(super) struct Heads {
    pub(super) baseline: Head,
    pub(super) optimized: Head,
}

impl Heads {
    /// # 契約
    /// - 前: なし
    /// - 後: baseline のブロック (全ての演算の import) と最適化の段のブロック (メモリの import だけ) の module の頭
    pub(super) fn new() -> Heads {
        Heads { baseline: Head::new(Imports::All), optimized: Head::new(Imports::Memory) }
    }
}

/// `eip` から Guest SSA に持ち上げて最適化の段で訳した結果。
pub(super) enum Lifted {
    /// 最適化の段のブロック。
    Block(Block),
    /// 最初の命令を持ち上げない (Guest SSA が式にしない)。
    Unlifted,
    /// 持ち上げたが、最適化の段で module を作れない。
    Unemitted,
}

/// `eip` から baseline の段で翻訳する (計測器の枠 [`Phase::Translate`] の中で)。
///
/// # 契約
/// - 前: なし
/// - 拒む: 翻訳できなければ `None`
/// - 後: translate と同じく `eip` から段の選び方 `profile` で切り出して訳したブロック。翻訳できなければ `None`。その間は計測器の翻訳の枠に入る
/// - 変える: bus, meter
pub(super) fn baseline<B: Backing, R: Meter + ?Sized>(bus: &mut B, eip: u32, gate: Option<Gate>, profile: TargetProfile, head: &Head, meter: &mut R) -> Option<Block> {
    let open = meter.enter(Frame::Phase(Phase::Translate));
    let block = translate(bus, eip, gate, profile, head);
    meter.leave(open);
    block
}

/// `eip` から持ち上げ、簡約と重複ロードの削減をして、最適化の段で訳す。
///
/// # 契約
/// - 前: なし
/// - 後: `eip` から持ち上げ、簡約と重複ロードの削減をして最適化の段で訳したブロック。持ち上げる命令が無ければ Unlifted、module を作れなければ Unemitted。段ごとに計測器の枠に入る。重複ロードの削減が読み出しを除いたら `stats.deduped` を一つ足す (そのときだけ簡約し直す)
/// - 変える: bus, meter, stats.deduped
pub(super) fn lift<B: Backing, R: Meter + ?Sized>(bus: &mut B, eip: u32, gate: Option<Gate>, head: &Head, stats: &mut Stats, meter: &mut R) -> Lifted {
    let open = meter.enter(Frame::Phase(Phase::Lift));
    let lifted = sake_ssa::lift::lift(bus, eip, gate);
    meter.leave(open);
    let open = meter.enter(Frame::Phase(Phase::Simplify));
    let simple = sake_ssa::simplify::simplify(&lifted);
    meter.leave(open);
    let open = meter.enter(Frame::Phase(Phase::Dedupe));
    let deduped = sake_ssa::dedupe::dedupe_loads_changed(&simple);
    meter.leave(open);
    // 除いた読み出しが無ければ、簡約し直さず、無変更のブロックも複製しない。
    let lifted = match deduped {
        Some(deduped) => {
            stats.deduped = stats.deduped.saturating_add(1);
            let open = meter.enter(Frame::Phase(Phase::Simplify));
            let again = sake_ssa::simplify::simplify(&deduped);
            meter.leave(open);
            again
        }
        None => simple,
    };
    if lifted.steps.is_empty() {
        return Lifted::Unlifted;
    }
    let open = meter.enter(Frame::Phase(Phase::Emit));
    let wasm = crate::tier::module(head, &lifted);
    meter.leave(open);
    let Some(wasm) = wasm else { return Lifted::Unemitted };
    Lifted::Block(Block { start: eip, end: lifted.end, insts: lifted.steps.len(), bytes: lifted.end.wrapping_sub(eip), wasm })
}

/// 参照実行器で一つ実行する。止まったなら、その結果。
///
/// # 契約
/// - 前: なし
/// - 拒む: 参照実行器が止まらなければ `None`
/// - 後: 参照実行器で一命令実行し、完了した命令を `steps` と参照実行器の数と計測器に足し (記録を取るなら番地も記録する)、落ちた理由 `why` を一つ数える。止まったならその結果
/// - 変える: bus, coverage, cpu.fpu, cpu.regs, meter, stats.fallbacks, stats.interpreted, steps
pub(super) fn interpret<B: Bus, R: Meter + ?Sized>(cpu: &mut Cpu, bus: &mut B, why: Fallback, steps: &mut u64, stats: &mut Stats, coverage: &mut Option<Coverage>, meter: &mut R) -> Option<Ran> {
    stats.fallbacks.add(why);
    let open = meter.enter(Frame::Phase(Phase::Interpret));
    let stopped = interpret_one(cpu, bus, steps, stats, coverage, meter);
    meter.leave(open);
    stopped
}

/// 参照実行器で一つ実行する (枠に入らない)。止まったなら、その結果。
///
/// # 契約
/// - 前: なし
/// - 拒む: 参照実行器が止まらなければ `None`
/// - 後: 参照実行器で一命令実行し、完了した命令を `steps` と参照実行器の数と計測器の今の枠に足す (記録を取るなら、完了した命令の番地を記録する)。止まったならその結果
/// - 変える: bus, coverage, cpu.fpu, cpu.regs, meter, stats.interpreted, steps
pub(super) fn interpret_one<B: Bus, R: Meter + ?Sized>(cpu: &mut Cpu, bus: &mut B, steps: &mut u64, stats: &mut Stats, coverage: &mut Option<Coverage>, meter: &mut R) -> Option<Ran> {
    let eip = cpu.eip;
    let (done, stopped) = match step(cpu, bus) {
        Ok(_) => (1, None),
        Err(exit) => (completed(exit), Some(exit)),
    };
    *steps = steps.saturating_add(done);
    stats.interpreted = stats.interpreted.saturating_add(done);
    if let Some(coverage) = coverage.as_mut()
        && done > 0
    {
        coverage.interpret(eip);
    }
    R::steps(meter, done);
    stopped.map(|exit| Ran { exit, steps: *steps })
}

/// 参照実行器でまとめて実行するときの区切り (境界、実行量、命令の数) と、落ちた理由。
#[derive(Clone, Copy, Debug)]
pub(super) struct Bounds {
    pub(super) gate: Option<Gate>,
    pub(super) budget: u64,
    pub(super) limit: u16,
    pub(super) why: Fallback,
}

/// 参照実行器で、翻訳するときと同じ区切り (制御を移す命令、境界の手前、`bounds` の命令の数) まで実行する。
/// 止まったなら、その結果。
///
/// # 契約
/// - 前: なし
/// - 拒む: 区切りまで止まらなければ `None`
/// - 後: 参照実行器で、翻訳するときと同じ区切り (制御を移す命令、境界の手前、`limit` 個、実行量) まで実行し、落ちた理由 `why` を一つ数える。止まったならその結果。その間は計測器の参照実行器の枠に入る
/// - 変える: bus, coverage, cpu.fpu, cpu.regs, meter, stats.fallbacks, stats.interpreted, steps
pub(super) fn interpret_block<B: Bus, R: Meter + ?Sized>(cpu: &mut Cpu, bus: &mut B, bounds: Bounds, steps: &mut u64, stats: &mut Stats, coverage: &mut Option<Coverage>, meter: &mut R) -> Option<Ran> {
    let Bounds { gate, budget, limit, why } = bounds;
    stats.fallbacks.add(why);
    let open = meter.enter(Frame::Phase(Phase::Interpret));
    let mut done = 0u16;
    let stopped = loop {
        let ends = fetch_decode(bus, cpu.eip).is_ok_and(|inst| ends_block(inst.op));
        if let Some(ran) = interpret_one(cpu, bus, steps, stats, coverage, meter) {
            break Some(ran);
        }
        done = done.saturating_add(1);
        if ends || done >= limit || *steps >= budget || gate.is_some_and(|gate| gate.contains(cpu.eip)) {
            break None;
        }
    };
    meter.leave(open);
    stopped
}
