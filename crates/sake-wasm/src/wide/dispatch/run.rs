//! 翻訳したブロックを走らせる。

use crate::fusion::MultiplyAdd;
use sake_cpu::exec::BlockLimit;
use sake_guestmem::WidePage;
use sake_guestmem::backing::Backing;
use sake_isa::{Addr64, Gate};
use sake_meter::jit::Fallback;
use sake_meter::{Frame, Meter, Off, Phase};
use sake_ssa::Rounding;
use sake_ssa::lift::Reach;
use crate::wide::head::Head;
use crate::abi::Code;
use crate::cache::{Heat, Limits};
use crate::dispatch::{BATCH_MOST, Broken};
use super::{Arch, Bounds, Engine, Form, Ran, Shape, WideTranslator, compile, interpret, notice};

impl<I: Arch, E: Engine<I, Module = M>, M> WideTranslator<I, E, M> {
    /// 置いているブロックを全て捨て、module を実行器へ返す。
    ///
    /// # 契約
    /// - 後: つなぎを外し、置いているブロックを全て捨てて module を実行器へ返し、冷たい入口の数も忘れる @test(translated_programs_end_as_the_reference)
    pub fn forget(&mut self) {
        self.forget_with_memory(super::super::MemoryPath::Guarded);
    }

    /// 置いているブロックを全て捨て、次の実行のメモリへの経路を決める。
    ///
    /// # 契約
    /// - 後: [`WideTranslator::forget`] と同じく置き場を空にし、次に翻訳する形を `path` にする @test(wide_memory_path_changes_only_between_empty_caches)
    pub fn forget_with_memory(&mut self, path: super::super::MemoryPath) {
        self.shelf.forget();
        self.seen.clear();
        self.rounding = Rounding::Exact;
        self.memory_path = path;
    }

    /// 不正確の印が初めて立ったなら、立っていないと仮定したブロックを捨てて、これからは立っている形で翻訳する。
    ///
    /// # 契約
    /// - 後: `cpu` の印が立っていれば、仮定は立っている方 (実行器の積和が一度だけ丸めるなら [`Rounding::Fused`]) で、立っていない仮定のブロックは置いていない。他は何も変えない @test(a_loop_of_exact_floats_stays_translated_until_the_first_rounding)
    pub(super) fn follow(&mut self, cpu: &I::Cpu) {
        if self.rounding == Rounding::Exact && I::rounding(cpu) == Rounding::Rounded {
            self.rounding = match self.shelf.engine.multiply_add() {
                MultiplyAdd::Once => Rounding::Fused,
                MultiplyAdd::Unproven => Rounding::Rounded,
            };
            self.shelf.stored.discard(|content| content.form == Form::Exact);
            for start in self.shelf.blocks.starts(|content| content.form == Form::Exact) {
                self.shelf.discard(start);
            }
        }
    }

    /// 番地 `start` から翻訳して置く。もうすぐ翻訳する冷たい入口も一緒に翻訳し、一つの module にまとめて読み込む。
    ///
    /// # 契約
    /// - 拒む: 実行器が読み込めなければ `Engine`
    /// - 後: `start` のブロックを置いて `true`。翻訳できない、上限より大きい、置けないなら `false`。冷たい入口は番地の順に、まとめた数が BATCH_MOST 個まで、バイト数の合計が上限まで一緒に置く @test(any_x64_cache_limits_run_the_same_as_the_reference)
    /// - 失敗: 変えうる bus, meter, self.shelf, self.head — 上限で空にした置き場、翻訳した数、実行器の失敗の理由、初めて使う翻訳の頭
    pub(super) fn place<B: Backing<Addr64, WidePage>, R: Meter + ?Sized>(&mut self, bus: &mut B, start: Addr64, gate: Option<Gate<Addr64>>, meter: &mut R) -> Result<bool, Broken<E::Error>> {
        let Limits { blocks, bytes: most } = self.shelf.blocks.limits();
        if blocks == 0 {
            return Ok(false);
        }
        let shape = Shape { gate, limit: self.profile.block_limit, rounding: self.rounding, regions: self.profile.regions, memory_path: self.memory_path };
        let head = self.head.get_or_insert_with(Head::new);
        let Some(first) = compile::<I, B, R>(bus, start, shape, head, &self.seen, &mut self.shelf.stats, meter) else { return Ok(false) };
        let mut bytes = first.wasm.len();
        if bytes > most {
            return Ok(false);
        }
        let mut batch = vec![first];
        while batch.len() < BATCH_MOST {
            let Some(next) = self.shelf.cold.pop_warm() else { break };
            let Some(block) = compile::<I, B, R>(bus, next, shape, head, &self.seen, &mut self.shelf.stats, meter) else { continue };
            let Some(total) = bytes.checked_add(block.wasm.len()).filter(|total| *total <= most) else { continue };
            bytes = total;
            self.shelf.cold.forget(next);
            batch.push(block);
        }
        for _ in &batch {
            self.shelf.stats.translated = self.shelf.stats.translated.saturating_add(1);
            self.shelf.stats.optimized = self.shelf.stats.optimized.saturating_add(1);
        }
        self.shelf.load(bus, batch, gate, meter).map_err(Broken::Engine)
    }

    /// 参照実行器の `run` と同じ契約で、最大 `budget` 個の命令を実行する。
    ///
    /// # 契約
    /// - 拒む: 実行器が失敗するか、生成したコードが約束に合わない (作らない理由、実行量を越えた実行) なら `Broken`
    /// - 後: 参照実行器の run と同じ止まり方・命令の数・CPU の状態・メモリで、最大 `budget` 個の命令を実行する @test(x64_runs_match_the_reference_at_every_budget) @test(any_x64_cache_limits_run_the_same_as_the_reference)
    /// - 失敗: 変えうる bus, cpu, self.shelf, self.head, self.rounding — 失敗の前に実行した命令の分と置き場。呼び出し側は実行を止める @test(a_failing_wide_engine_stops_the_run_with_its_error)
    #[flux_rs::spec(fn<B>(&mut Self, &mut I::Cpu, &mut B, Option<Gate<Addr64>>, u64) -> Result<Ran<I::Exit>, Broken<E::Error>>)]
    pub fn run<B: Backing<Addr64, WidePage>>(&mut self, cpu: &mut I::Cpu, bus: &mut B, gate: Option<Gate<Addr64>>, budget: u64) -> Result<Ran<I::Exit>, Broken<E::Error>> {
        self.run_metered(cpu, bus, gate, budget, &mut Off)
    }

    /// [`WideTranslator::run`] と同じく実行し、段ごとの枠と実行した命令の数を計測器 `meter` に伝える。
    ///
    /// # 契約
    /// - 拒む: WideTranslator::run と同じ
    /// - 後: WideTranslator::run と同じ止まり方・命令の数・CPU の状態・メモリ。実行した命令は全て一度ずつ計測器に伝える @test(x64_runs_match_the_reference_at_every_budget)
    /// - 失敗: 変えうる bus, cpu, meter, self.shelf, self.head, self.rounding — WideTranslator::run と同じ @test(a_failing_wide_engine_stops_the_run_with_its_error)
    #[flux_rs::spec(fn<B, R>(&mut Self, &mut I::Cpu, &mut B, Option<Gate<Addr64>>, u64, &mut R) -> Result<Ran<I::Exit>, Broken<E::Error>>)]
    pub fn run_metered<B: Backing<Addr64, WidePage>, R: Meter + ?Sized>(&mut self, cpu: &mut I::Cpu, bus: &mut B, gate: Option<Gate<Addr64>>, budget: u64, meter: &mut R) -> Result<Ran<I::Exit>, Broken<E::Error>> {
        self.shelf.resume(bus, gate);
        self.follow(cpu);
        // 失敗した実行は封じない (`?` で返り、次の実行はつなぎを外してから始める)。
        let mut steps = 0u64;
        let heat = Heat { translate_after: self.profile.translate_after, batch_after: self.profile.batch_after, most: self.shelf.blocks.limits().blocks };
        let bounds = Bounds { gate, budget, limit: self.profile.block_limit, why: Fallback::Cold };
        let exit = loop {
            let at = I::pc(cpu);
            if gate.is_some_and(|gate| gate.contains(at)) {
                break I::gate(at);
            }
            if steps >= budget {
                break I::BUDGET;
            }
            // 参照実行器へ任せるなら、その区切り。
            let mut fallback = None;
            // 任せると決める前に解読した今の番地の命令 (参照実行器でもう一度は解読しない)。
            let mut decoded = None;
            if I::traps_after_each(cpu) {
                fallback = Some(Bounds { limit: BlockLimit::ONE, why: Fallback::Inside, ..bounds });
            } else if !self.shelf.available(bus, at, gate, (), meter) && !self.shelf.recall(bus, at, gate, (), meter).map_err(Broken::Engine)? {
                let inst = match I::decode(bus, at) {
                    Ok(inst) => inst,
                    Err(exit) => break exit,
                };
                decoded = Some(inst);
                if matches!(I::reach(inst), Reach::Before(_)) {
                    fallback = Some(Bounds { limit: BlockLimit::ONE, why: Fallback::Unplaced, ..bounds });
                } else if self.shelf.cold.entered(at, heat) {
                    fallback = Some(bounds);
                } else if !self.place(bus, at, gate, meter)? {
                    fallback = Some(Bounds { why: Fallback::Unplaced, ..bounds });
                }
            }
            if fallback.is_none() {
                decoded = None;
                self.shelf.link(bus, at, meter).map_err(Broken::Engine)?;
                let left = budget.saturating_sub(steps);
                let (code, done) = self.enter_block(cpu, bus, at, left, meter)?;
                steps = steps.saturating_add(done);
                match code {
                    Code::Next => {}
                    Code::Interpret => fallback = Some(Bounds { limit: BlockLimit::ONE, why: Fallback::Inside, ..bounds }),
                    // 領域は、実行量を使い切った所でも次のブロックが入らなければ Short で返る。そのときは参照実行器で一つも実行しない。
                    Code::Short => fallback = (steps < budget).then_some(Bounds { why: Fallback::Short, ..bounds }),
                    Code::Budget | Code::Fault | Code::Trap => return Err(Broken::Code(code.number())),
                }
            }
            let Some(bounds) = fallback else { continue };
            // 生成したコードを呼んだ後は番地とメモリが変わっているので、解読し直す。
            let inst = match decoded {
                Some(inst) => inst,
                None => match I::decode(bus, I::pc(cpu)) {
                    Ok(inst) => inst,
                    Err(exit) => {
                        self.follow(cpu);
                        break exit;
                    }
                },
            };
            let ran = interpret::<I, B, R>(cpu, bus, inst, bounds, &mut steps, &mut self.shelf.stats, meter);
            if let Some(block) = ran.branched
                && matches!(bounds.why, Fallback::Cold)
                && ran.stopped.is_none()
            {
                notice::<I, B>(bus, block, I::pc(cpu), bounds, &mut self.seen, heat.most);
            }
            self.follow(cpu);
            if let Some(exit) = ran.stopped {
                break exit;
            }
        };
        self.shelf.chain.seal(bus, gate);
        Ok(Ran { exit, steps })
    }

    /// 置いたブロック `at` を実行量 `left` で呼び、返った理由と実行した命令の数を返す。
    ///
    /// # 契約
    /// - 前: 先頭 `at` のブロックは置いてあり、境界と世代は確かめてある @caller
    /// - 拒む: 実行器が失敗すれば `Engine`、知らない理由の番号なら `Code`、実行量を越えて実行したら `Overrun`
    /// - 後: ブロック (とつないだブロック) を実行した状態とメモリ。途中でつなぎを外していれば覚えも消し、走らせている間に自分の頁が書かれたブロックは捨てる @test(x64_code_rewritten_by_a_linked_block_runs_anew)
    /// - 失敗: 変えうる bus, cpu, meter, self.shelf — 失敗の前に実行した命令の分
    #[flux_rs::spec(fn<B, R>(&mut Self, &mut I::Cpu, &mut B, Addr64, u64, &mut R) -> Result<(Code, u64), Broken<E::Error>>)]
    pub(super) fn enter_block<B: Backing<Addr64, WidePage>, R: Meter + ?Sized>(&mut self, cpu: &mut I::Cpu, bus: &mut B, at: Addr64, left: u64, meter: &mut R) -> Result<(Code, u64), Broken<E::Error>> {
        let Some(entry) = self.shelf.blocks.get_mut(at) else { return Ok((Code::Next, 0)) };
        let first = entry.entered();
        // 初めての呼び出しだけ枠に入る (よく走るブロックの呼び出しごとに時計を読まない)。
        let open = first.then(|| meter.enter(Frame::Phase(Phase::FirstCall)));
        let called = self.shelf.engine.call(&entry.module, cpu, bus, left, entry.running(), &self.shelf.chain);
        if let Some(open) = open {
            meter.leave(open);
        }
        let called = called.map_err(Broken::Engine)?;
        meter.steps(called.steps.min(left));
        let stats = &mut self.shelf.stats;
        stats.calls = stats.calls.saturating_add(1);
        stats.compiled = stats.compiled.saturating_add(called.steps);
        stats.optimized_steps = stats.optimized_steps.saturating_add(called.steps);
        if called.unlinked {
            self.shelf.chain.clear();
            bus.unwatch();
        }
        if called.steps > left {
            return Err(Broken::Overrun);
        }
        let code = Code::from_number(called.code).ok_or(Broken::Code(called.code))?;
        meter.block(sake_meter::BlockRun { entry: at.get(), tier: sake_meter::Tier::Optimized, steps: called.steps, exit: code.exit() });
        Ok((code, called.steps))
    }
}
