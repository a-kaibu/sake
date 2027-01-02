//! ゲストを走らせる。

use sake_cpu::exec::{Exit, Gate, Ran, reported};
use sake_cpu::segment::Empty;
use sake_cpu::Cpu;
use sake_meter::{Frame, Meter, Off, Phase};
use crate::abi::{Code, trap_from};
use crate::cache::Heat;
use crate::emit::{COLD_RUNS, WARM_RUNS, Tiering};
use sake_guestmem::backing::Backing;
use super::coverage::Stage;
use sake_meter::jit::Fallback;
use super::stages::{Bounds, fitting, interpret, interpret_block, shape};
use super::*;

impl<E, M> Translator<E, M> {
    /// [`sake_cpu::exec::run`] と同じ契約で、最大 `budget` 個の命令を実行する。
    ///
    /// # 契約
    /// - 拒む: 実行器が失敗するか、生成したコードが約束に合わない (知らない理由・トラップ、失敗したアクセスの無い Fault、実行量を越えた実行) なら `Broken`
    /// - 後: sake_cpu::exec::run と同じ止まり方・命令の数・CPU の状態・メモリで、最大 `budget` 個の命令を実行する。別のメモリなら置き場を空にする。前の実行の終わりに封じた印が保たれていればつなぎを残し、そうでなければ外してから始め、成功した実行の終わりに印を封じる @test(links_survive_between_runs_until_what_they_rely_on_changes) @test(every_run_matches_the_reference_from_cold_to_optimized) @test(any_cache_limits_run_the_same_as_the_reference) @test(random_programs_run_the_same_as_the_reference)
    /// - 失敗: 変えうる bus, cpu, self.shelf, self.empty, self.shapes, self.coverage, self.heads, self.sync — 失敗の前に実行した命令の分と置き場、初めて使う翻訳の頭。呼び出し側は実行を止める (最初のブロックを読み込めなければ cpu と bus は変わらない) @test(a_failing_engine_stops_the_run_with_its_error)
    #[flux_rs::spec(fn<B>(&mut Self, &mut Cpu, &mut B, Option<Gate>, u64) -> Result<Ran, Broken<E::Error>>)]
    pub fn run<B: Backing>(&mut self, cpu: &mut Cpu, bus: &mut B, gate: Option<Gate>, budget: u64) -> Result<Ran, Broken<E::Error>>
    where
        E: Engine<Module = M>,
    {
        self.run_metered(cpu, bus, gate, budget, &mut Off)
    }

    /// 空のセグメントが、置いたブロックを翻訳したときと違えば、置き場を空にする (ブロックは置き場の外に残し、同じ状態に
    /// 戻れば訳し直さない)。
    ///
    /// # 契約
    /// - 後: 空のセグメントが `empty` でなければ、置き場と形の覚えを空にしてコードの頁を外す。同じなら何も変えない @test(an_access_through_an_empty_segment_faults_in_every_tier)
    fn segments<B: Backing>(&mut self, empty: Empty, bus: &mut B)
    where
        E: Engine<Module = M>,
    {
        if self.empty != empty {
            self.shelf.park();
            bus.release_code();
            self.shapes.clear();
            self.empty = empty;
        }
    }

    /// [`Translator::run`] と同じく実行し、段ごとの枠と実行した命令の数を計測器 `meter` に伝える。
    ///
    /// # 契約
    /// - 拒む: Translator::run と同じ
    /// - 後: Translator::run と同じ止まり方・命令の数・CPU の状態・メモリ。参照実行器・翻訳・持ち上げ・簡約・重複ロードの削減・生成・読み込み・初めての呼び出し・つなぎ・置き場を空にする間はその段の枠に入り、実行した命令は全て一度ずつ計測器に伝える @test(a_metered_run_matches_the_unmetered_run_and_reports_every_step)
    /// - 失敗: 変えうる bus, cpu, meter, self.shelf, self.empty, self.shapes, self.coverage, self.heads, self.sync — Translator::run と同じ @test(a_failing_engine_stops_the_run_with_its_error)
    #[flux_rs::spec(fn<B, R>(&mut Self, &mut Cpu, &mut B, Option<Gate>, u64, &mut R) -> Result<Ran, Broken<E::Error>>)]
    pub fn run_metered<B: Backing, R: Meter + ?Sized>(&mut self, cpu: &mut Cpu, bus: &mut B, gate: Option<Gate>, budget: u64, meter: &mut R) -> Result<Ran, Broken<E::Error>>
    where
        E: Engine<Module = M>,
    {
        self.segments(cpu.selectors.empty(), bus);
        if self.shelf.resume(bus, gate) {
            self.shapes.clear();
        }
        // 失敗した実行は封じない (`?` で返り、次の実行はつなぎを外してから始める)。
        let mut steps = 0u64;
        let heat = Heat { translate_after: self.profile.translate_after, batch_after: self.profile.batch_after, most: self.shelf.blocks.limits().blocks };
        let mut recent = [None; 2];
        let bounds = Bounds { gate, budget, limit: self.profile.block_limit, why: Fallback::Cold };
        let ran = loop {
            if gate.is_some_and(|gate| gate.contains(cpu.eip)) {
                break Ran { exit: Exit::Gate(cpu.eip), steps };
            }
            if steps >= budget {
                break Ran { exit: Exit::Budget, steps };
            }
            let eip = cpu.eip;
            if !self.shelf.available(bus, eip, gate, self.empty, meter) && !self.shelf.recall(bus, eip, gate, self.empty, meter).map_err(Broken::Engine)? {
                // 一つか二つの冷たい入口を回る周のほか、境界へ戻らずに計算が続く所も早く訳す。
                // 一部だけを訳している間、訳していない続きへ移るたびに実行器を呼び直すため。
                let threshold = if self.profile.tiering == Tiering::Adaptive && (steps >= 256 || recent.contains(&Some(eip))) {
                    Heat { translate_after: heat.translate_after.min(COLD_RUNS), batch_after: heat.batch_after.min(WARM_RUNS), ..heat }
                } else {
                    heat
                };
                if self.shelf.cold.entered(eip, threshold) {
                    recent = [recent[1], Some(eip)];
                    if let Some(ran) = interpret_block(cpu, bus, bounds, &mut steps, &mut self.shelf.stats, &mut self.coverage, meter) {
                        break ran;
                    }
                    continue;
                }
                if !self.place(bus, eip, gate, shape(cpu), meter)? {
                    if let Some(ran) = interpret(cpu, bus, Fallback::Unplaced, &mut steps, &mut self.shelf.stats, &mut self.coverage, meter) {
                        break ran;
                    }
                    continue;
                }
            }
            // 記録を取る間は、どのブロックが命令を実行したかを呼び出しごとに数えるので、つながない。
            if self.coverage.is_none() {
                self.shelf.link(bus, eip, meter).map_err(Broken::Engine)?;
            }
            let Some(entry) = self.shelf.blocks.get_mut(eip) else { continue };
            // 段は印を付ける前に写す (可変で借りた後に同じ欄を型紙で分けると Flux が止まる)。
            let tier = entry.content.tier;
            let first = entry.entered();
            let (stage, tier) = match tier {
                Tier::Baseline(_) | Tier::Settled => (Stage::Baseline, sake_meter::Tier::Baseline),
                Tier::Optimized(_) => (Stage::Optimized, sake_meter::Tier::Optimized),
            };
            let module = &entry.module;
            let code = entry.running();
            let own = code.span.first;
            let left = budget.saturating_sub(steps);
            // 初めての呼び出しだけ枠に入る (よく走るブロックの呼び出しごとに時計を読まない)。
            let open = first.then(|| meter.enter(Frame::Phase(Phase::FirstCall)));
            let called = self.shelf.engine.call(module, cpu, bus, crate::abi::Run { budget: left, sync: self.sync }, code, &self.shelf.chain);
            if let Some(open) = open {
                meter.leave(open);
            }
            let called = called.map_err(Broken::Engine)?;
            if let Some(coverage) = self.coverage.as_mut()
                && called.steps > 0
            {
                coverage.called.insert((own.start, stage), own.bytes);
            }
            meter.steps(called.steps.min(left));
            self.shelf.stats.calls = self.shelf.stats.calls.saturating_add(1);
            if called.unlinked {
                self.shelf.chain.clear();
                bus.unwatch();
            }
            if called.steps > left || called.optimized_steps > called.steps {
                return Err(Broken::Overrun);
            }
            steps = steps.saturating_add(called.steps);
            self.shelf.stats.compiled = self.shelf.stats.compiled.saturating_add(called.steps);
            self.shelf.stats.optimized_steps = self.shelf.stats.optimized_steps.saturating_add(called.optimized_steps);
            let code = Code::from_number(called.code).ok_or(Broken::Code(called.code))?;
            // 段を上げる前に、走ったブロックを見る。
            let unfit = if code == Code::Interpret { self.unfit(called.running, fitting(cpu)) } else { None };
            // 走らせている間に自分の頁が書かれたブロックは、すぐ捨てる。
            if self.shelf.blocks.current(bus, eip, gate) {
                self.count(bus, eip, gate, shape(cpu), meter)?;
            } else {
                self.shelf.remove(eip);
            }
            meter.block(sake_meter::BlockRun { entry: eip.into(), tier, steps: called.steps, exit: code.exit() });
            match code {
                Code::Budget | Code::Next => {}
                Code::Fault => {
                    // 参照実行器と同じく、読んで書き戻す命令の読み出しの失敗は書き込みの失敗として報せる。
                    let fault = called.fault.ok_or(Broken::NoFault)?;
                    let fault = reported(bus, cpu.eip, fault);
                    break Ran { exit: Exit::Fault(fault), steps };
                }
                Code::Trap => {
                    let trap = trap_from(called.trap).ok_or(Broken::Trap(called.trap))?;
                    break Ran { exit: Exit::Trap(trap), steps };
                }
                Code::Interpret => {
                    if let Some(shape) = unfit {
                        self.reshape(bus, called.running, gate, shape, meter)?;
                    }
                    if let Some(ran) = interpret(cpu, bus, Fallback::Inside, &mut steps, &mut self.shelf.stats, &mut self.coverage, meter) {
                        break ran;
                    }
                }
                // 周の入口へ戻った: 参照実行器が翻訳と同じ区切りまで (実行量の中で) 実行し直す。
                // 領域の途中のブロックの入口なら、実行量が残っていないこともある。
                Code::Short if steps >= budget => {}
                Code::Short => {
                    if let Some(ran) = interpret_block(cpu, bus, Bounds { why: Fallback::Short, ..bounds }, &mut steps, &mut self.shelf.stats, &mut self.coverage, meter) {
                        break ran;
                    }
                }
            }
        };
        self.shelf.chain.seal(bus, gate);
        Ok(ran)
    }
}
