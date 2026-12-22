//! 実行の統括 ([`super`]) が使う段: Guest SSA への持ち上げから最適化の段の生成まで、baseline の
//! 翻訳、参照実行器での実行。どれも計測器の枠 ([`Phase`]) の中で行う。

use sake_cpu::Cpu;
use sake_cpu::segment::Empty;
use sake_cpu::exec::{BlockLimit, Bus, Decoded, Gate, Ran, completed, decode_at, step_decoded};
use sake_meter::{Frame, Meter, Phase};
use sake_ssa::lift::{Extent, Reach};

use super::{Backing, Coverage, Fallback, Stats};
use crate::compiler::{Compiler, Error};
use crate::emit::TargetProfile;
use crate::head::{Head, Imports};
use crate::translate::{Block, touches_empty, translate};

/// ブロックの module の頭: baseline のブロック (全ての演算の import) と最適化の段のブロック (メモリの
/// 読み書きの import だけ)。
pub(super) struct Heads {
    pub(super) baseline: Head,
    pub(super) optimized: Compiler,
}

impl Heads {
    /// # 契約
    /// - 後: baseline のブロック (全ての演算の import) と、命令 `limit` 個までの最適化の段のブロック (メモリの import だけ) の module の頭 @test(every_block_limit_holds_in_every_tier)
    pub(super) fn new(limit: BlockLimit) -> Heads {
        Heads { baseline: Head::new(Imports::All), optimized: Compiler::default().with_limit(limit) }
    }
}

/// `eip` から baseline の段で翻訳する (計測器の枠 [`Phase::Translate`] の中で)。
///
/// # 契約
/// - 拒む: 翻訳できないか、空のセグメント `empty` に触れうる命令があれば `None` (参照実行器が #GP を起こす)
/// - 後: translate と同じく `eip` から段の選び方 `profile` で切り出して訳したブロック。その間は計測器の翻訳の枠に入る
/// - 変える: bus, meter
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットで回る)
#[flux_rs::spec(fn<B, R>(&mut B, u32, Option<Gate>, Empty, TargetProfile, &Head, &mut R) -> Option<Block>)]
pub(super) fn baseline<B: Backing, R: Meter + ?Sized>(bus: &mut B, eip: u32, gate: Option<Gate>, empty: Empty, profile: TargetProfile, head: &Head, meter: &mut R) -> Option<Block> {
    let open = meter.enter(Frame::Phase(Phase::Translate));
    let block = if touches_empty(bus, eip, gate, empty, profile.block_limit) { None } else { translate(bus, eip, gate, profile, head) };
    meter.leave(open);
    block
}

/// `eip` から持ち上げ、簡約と重複ロードの削減をして、最適化の段で訳す。
///
/// # 契約
/// - 拒む: 持ち上げる命令が無ければ Empty、module を作れないか、空のセグメント `empty` に触れうる命令があれば Unemitted
/// - 後: `eip` から持ち上げて最適化の段で訳したブロック。段ごとに計測器の枠に入る。重複ロードを除いたら `stats.deduped` を一つ足す
/// - 変える: bus, meter, stats.deduped
/// - 失敗: 変えうる bus, meter, stats.deduped — 実行した段までの読み出しと計測は残る
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットで回る)
#[flux_rs::spec(fn<B, R>(&mut B, u32, Option<Gate>, Empty, &Compiler, &mut Stats, &mut R) -> Result<Block, Error>)]
pub(super) fn lift<B: Backing, R: Meter + ?Sized>(bus: &mut B, eip: u32, gate: Option<Gate>, empty: Empty, compiler: &Compiler, stats: &mut Stats, meter: &mut R) -> Result<Block, Error> {
    if touches_empty(bus, eip, gate, empty, compiler.limit) {
        return Err(Error::Unemitted);
    }
    let prepared = crate::tier::prepare_with(bus, eip, gate, compiler.passes, compiler.limit, meter);
    if prepared.deduped {
        stats.deduped = stats.deduped.saturating_add(1);
    }
    compiler.emit(&prepared, meter)
}

/// 参照実行器で一つ実行する。止まったなら、その結果。
///
/// # 契約
/// - 拒む: 参照実行器が止まらなければ `None`
/// - 後: 参照実行器で一命令実行し、完了した命令を `steps` と参照実行器の数と計測器に足し (記録を取るなら番地も記録する)、落ちた理由 `why` を一つ数える。止まったならその結果
/// - 変える: bus, coverage, cpu.fpu, cpu.regs, meter, stats.fallbacks, stats.interpreted, steps, cpu.sse
///
/// 篩型で絞らない: 整数はどの値でも (実行の制御を動かすだけ)
#[flux_rs::spec(fn<B, R>(&mut Cpu, &mut B, Fallback, &mut u64, &mut Stats, &mut Option<Coverage>, &mut R) -> Option<Ran>)]
pub(super) fn interpret<B: Bus, R: Meter + ?Sized>(cpu: &mut Cpu, bus: &mut B, why: Fallback, steps: &mut u64, stats: &mut Stats, coverage: &mut Option<Coverage>, meter: &mut R) -> Option<Ran> {
    stats.fallbacks.add(why);
    let open = meter.enter(Frame::Fallback(why));
    let decoded = decode_at(bus, cpu.eip);
    let stopped = interpret_one(cpu, bus, decoded, steps, stats, coverage, meter);
    meter.leave(open);
    stopped
}

/// 参照実行器で、解読した命令 `decoded` を一つ実行する (枠に入らない。解読し直さない)。止まったなら、その結果。
///
/// # 契約
/// - 拒む: 参照実行器が止まらなければ `None`
/// - 後: 参照実行器で一命令 (今の EIP で解読した `decoded`) 実行し、完了した命令を `steps` と参照実行器の数と計測器の今の枠に足す (記録を取るなら、完了した命令の番地を記録する)。止まったならその結果
/// - 変える: bus, coverage, cpu.fpu, cpu.regs, cpu.sse, meter, stats.interpreted, steps
///
/// 篩型で絞らない: 整数はどの値でも (実行の制御を動かすだけ)
#[flux_rs::spec(fn<B, R>(&mut Cpu, &mut B, Decoded, &mut u64, &mut Stats, &mut Option<Coverage>, &mut R) -> Option<Ran>)]
pub(super) fn interpret_one<B: Bus, R: Meter + ?Sized>(cpu: &mut Cpu, bus: &mut B, decoded: Decoded, steps: &mut u64, stats: &mut Stats, coverage: &mut Option<Coverage>, meter: &mut R) -> Option<Ran> {
    let eip = cpu.eip;
    let (done, stopped) = match step_decoded(cpu, bus, decoded) {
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
    pub(super) limit: BlockLimit,
    pub(super) why: Fallback,
}

/// 参照実行器で、最適化の段のブロックと同じ区切り ([`Extent`]、境界の手前、`bounds` の命令の数) まで実行する。
/// 止まったなら、その結果。
///
/// # 契約
/// - 拒む: 区切りまで止まらなければ `None`
/// - 後: 参照実行器で、最適化の段のブロックと同じ区切り (分岐の後、持ち上げない命令の手前、境界の手前、`limit` 個、実行量) まで実行し (最初の命令を持ち上げないなら、それだけを実行する)、落ちた理由 `why` を一つ数える。止まったならその結果。その間は計測器の参照実行器の枠に入る @test(cold_runs_enter_only_where_translated_blocks_start)
/// - 変える: bus, coverage, cpu.fpu, cpu.regs, meter, stats.fallbacks, stats.interpreted, steps, cpu.sse
///
/// 篩型で絞らない: 整数はどの値でも (実行の制御を動かすだけ)
#[flux_rs::spec(fn<B, R>(&mut Cpu, &mut B, Bounds, &mut u64, &mut Stats, &mut Option<Coverage>, &mut R) -> Option<Ran>)]
pub(super) fn interpret_block<B: Bus, R: Meter + ?Sized>(cpu: &mut Cpu, bus: &mut B, bounds: Bounds, steps: &mut u64, stats: &mut Stats, coverage: &mut Option<Coverage>, meter: &mut R) -> Option<Ran> {
    let Bounds { gate, budget, limit, why } = bounds;
    stats.fallbacks.add(why);
    let open = meter.enter(Frame::Fallback(why));
    let mut done = 0usize;
    let mut extent = Extent::default();
    let stopped = loop {
        // 区切りを調べた解読をそのまま実行する (同じ命令を二度読んで解読しない)。
        let decoded = decode_at(bus, cpu.eip);
        let reach = decoded.inst().map_or(Reach::Inside, |inst| extent.take(inst.op));
        if done > 0 && matches!(reach, Reach::Before(_)) {
            break None;
        }
        if let Some(ran) = interpret_one(cpu, bus, decoded, steps, stats, coverage, meter) {
            break Some(ran);
        }
        done = done.saturating_add(1);
        if reach != Reach::Inside || limit.reached(done) || *steps >= budget || gate.is_some_and(|gate| gate.contains(cpu.eip)) {
            break None;
        }
    };
    meter.leave(open);
    stopped
}
