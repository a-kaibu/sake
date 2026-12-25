//! 実行統括の計測点: 枠の出入りを実行器が持つ計測器 ([`super::Metered`]) へ伝え、標本を取る間隔が
//! あれば、実行権の予算を間隔ごとに分けて実行し、その前にゲストの呼び出しの連なりの標本を取る。
//!
//! 予算を分けて実行しても、実行器の契約 (参照実行器の `exec::run` と同じ止まり方・命令の数・状態)
//! から、続けて実行したのと同じ結果になる。crates/sake/tests/profile.rs が、計測した実行と
//! 計測しない実行の終わり方・命令の数・出力が同じことを確かめる。

use kome::{Effect, Instant, RunPermit};
use sake_cpu::Cpu;
use sake_cpu::exec::{Exit, Ran};
use sake_meter::{Frame, KomeOp, Open, Phase};

use super::{Executor, GATE, Idle, Runtime, sample};
use crate::host::Host;
use crate::mem::{Memory, MemoryBroken};
use crate::end::End;
use crate::run::Wait;
use crate::win::Windows;

/// 一度の実行の結果: 実行器の結果と、メモリの経路の障害と、最後に失敗したアクセスの理由。
pub(super) type Executed = (Result<Ran, &'static str>, Option<MemoryBroken>, Option<kome::MemFault>);

impl<H: Host, X: Executor> Runtime<H, X> {
    /// 計測器があれば、枠 `frame` に入る。
    ///
    /// # 契約
    /// - 後: 実行器が計測器を持てば今の枠の内側に `frame` を開いてその札、持たなければ深さ 0 の札 @test(a_profiled_run_matches_the_plain_run_and_names_its_frames)
    /// - 変える: self.executor
    pub(super) fn enter(&mut self, frame: Frame) -> Open {
        if !X::METERED {
            return Open::at(0);
        }
        match self.executor.meter() {
            Some(meter) => meter.enter(frame),
            None => Open::at(0),
        }
    }

    /// 計測器があれば、札 `open` の枠を閉じる。
    ///
    /// # 契約
    /// - 後: 実行器が計測器を持てば `open` の枠を閉じる @test(a_profiled_run_matches_the_plain_run_and_names_its_frames)
    /// - 変える: self.executor
    pub(super) fn leave(&mut self, open: Open) {
        if !X::METERED {
            return;
        }
        if let Some(meter) = self.executor.meter() {
            meter.leave(open);
        }
    }

    /// 出力を渡す (出力の枠の中で)。
    ///
    /// # 契約
    /// - 後: 互換層が出した出力を、渡し方に従ってホストへ渡すか、取り出されるまで持つ
    /// - 変える: self.executor, self.held, self.host, self.outputs
    pub(super) fn output(&mut self) {
        let open = self.enter(Frame::Phase(Phase::Output));
        self.note_outputs();
        self.flush();
        self.leave(open);
    }

    /// kome の Effect を一つ取り出す (kome の操作の枠の中で)。
    ///
    /// # 契約
    /// - 拒む: 取り出す Effect が無ければ `None`
    /// - 後: kome の次の Effect
    /// - 変える: self.executor, self.kernel
    pub(super) fn poll_effect(&mut self) -> Option<Effect> {
        let open = self.enter(Frame::Kome(KomeOp::PollEffect));
        let effect = self.kernel.poll_effect();
        self.leave(open);
        effect
    }

    /// 次の出来事を待つ (待ちの枠の中で)。
    ///
    /// # 契約
    /// - 拒む: idle と同じ
    /// - 後: idle と同じ
    /// - 変える: self.clock_steps, self.executor, self.host, self.kernel
    /// - 失敗: 変えうる self.clock_steps, self.executor, self.host, self.kernel — idle と同じ
    pub(super) fn idled(&mut self, wait: Wait, refresh: Option<Instant>) -> Result<Idle, End> {
        let open = self.enter(Frame::Phase(Phase::Idle));
        let idle = self.idle(wait, refresh);
        self.leave(open);
        idle
    }

    /// 実行権の予算 `budget` だけ、`win` のプロセスのメモリの上で `cpu` を実行する (実行の枠の中で)。
    /// 計測器が標本の間隔を持てば、間隔ごとに分けて実行し、分けるたびにゲストの呼び出しの連なりの
    /// 標本を取ってその枠の中で実行する。
    ///
    /// # 契約
    /// - 後: 実行器で `budget` だけ (境界か予算か失敗で止まるまで) 実行した結果と、経路の障害と、最後に失敗したアクセスの理由。分けて実行しても、続けて実行したのと同じ止まり方と命令の数 @test(a_profiled_run_matches_the_plain_run_and_names_its_frames)
    /// - 変える: cpu, self.backings, self.executor, self.images, self.observed, self.region
    ///
    /// 篩型で絞らない: 実行量はどの値でも (動かすだけ)
    #[flux_rs::spec(fn(&mut Self, &Windows, &RunPermit, &mut Cpu, u64) -> Executed)]
    pub(super) fn execute(&mut self, win: &Windows, permit: &RunPermit, cpu: &mut Cpu, budget: u64) -> Executed {
        let open = self.enter(Frame::Phase(Phase::Execute));
        let executed = match self.sampling() {
            Some(interval) => self.sampled(win, win.thread_start(permit.thread()), permit, cpu, budget, interval.get()),
            None => self.run_once(win, permit, cpu, budget),
        };
        self.leave(open);
        executed
    }

    /// 計測器の標本の間隔。
    ///
    /// # 契約
    /// - 拒む: 計測器が無いか、標本を取らないなら `None`
    /// - 後: 実行器が持つ計測器の標本の間隔 @test(any_sampling_interval_gives_the_same_run)
    /// - 変える: self.executor
    fn sampling(&mut self) -> Option<core::num::NonZeroU64> {
        if !X::METERED {
            return None;
        }
        match self.executor.meter() {
            Some(meter) => meter.sampling(),
            None => None,
        }
    }

    /// 実行権の予算 `budget` だけ、`win` のプロセスのメモリの上で `cpu` を続けて実行する。
    ///
    /// # 契約
    /// - 後: 実行器で `budget` だけ (境界か予算か失敗で止まるまで) 実行した結果と、経路の障害と、最後に失敗したアクセスの理由 @test(a_profiled_run_matches_the_plain_run_and_names_its_frames)
    /// - 変える: cpu, self.backings, self.executor, self.region
    ///
    /// 篩型で絞らない: 実行量はどの値でも (動かすだけ)
    #[flux_rs::spec(fn(&mut Self, &Windows, &RunPermit, &mut Cpu, u64) -> Executed)]
    fn run_once(&mut self, win: &Windows, permit: &RunPermit, cpu: &mut Cpu, budget: u64) -> Executed {
        let blocks = X::blocks(&self.region);
        let mut memory = Memory::new(&self.kernel, win.process(), &mut self.backings, &mut self.region).with_blocks(blocks).in_run(permit);
        let ran = self.executor.run(cpu, &mut memory, GATE, budget);
        let broken = memory.broken();
        let fault = memory.fault();
        (ran, broken, fault)
    }

    /// 予算 `budget` を `interval` ごとに分けて実行し、分けるたびに標本を取ってその枠の中で実行する。
    /// `start` は実行するスレッドの開始関数。
    ///
    /// # 契約
    /// - 前: `interval` は 0 でない @caller
    /// - 後: 予算を使い切るか、予算以外で止まるか、経路の障害か実行器の失敗まで、`interval` ずつ実行した結果 (命令の数は合計)。同じスレッドが前の標本から `interval` 命令を実行していれば (またはスレッドが変われば) ゲストの呼び出しの連なりを標本の枠で読み直し、その関数の枠の中で実行する @test(sampling_keeps_its_interval_across_short_runs)
    /// - 変える: cpu, self.backings, self.executor, self.images, self.observed, self.region
    ///
    /// 篩型で絞らない: 実行量と間隔はどの値でも (動かすだけ)
    #[flux_rs::spec(fn(&mut Self, &Windows, Option<u32>, &RunPermit, &mut Cpu, u64, u64) -> Executed)]
    fn sampled(&mut self, win: &Windows, start: Option<u32>, permit: &RunPermit, cpu: &mut Cpu, budget: u64, interval: u64) -> Executed {
        if self.images.len() != win.image_count() {
            self.images = win.image_ranges();
        }
        let thread = permit.thread();
        let mut total = 0u64;
        loop {
            let chunk = budget.saturating_sub(total).min(interval);
            // 標本は同じスレッドが間隔の命令を実行するたびに取る (API の出入りで短く分かれた実行の区切り
            // ごとに取ると、標本を読む時間が実行を何倍も上回る)。間の実行は最後の標本の連なりの枠に入れる。
            let frames = match self.observed.last_sample.take() {
                Some(last) if last.thread == thread && last.since < interval => {
                    let frames = last.frames.clone();
                    self.observed.last_sample = Some(last);
                    frames
                }
                Some(_) | None => {
                    let open = self.enter(Frame::Phase(Phase::Sample));
                    let frames = {
                        let mut memory = Memory::new(&self.kernel, win.process(), &mut self.backings, &mut self.region);
                        sample::stack(cpu, &mut memory, &self.images, start, |addr| win.gate_frame(addr))
                    };
                    self.leave(open);
                    self.observed.last_sample = Some(super::observe::LastSample { thread, since: 0, frames: frames.clone() });
                    frames
                }
            };
            let mut opened = Vec::with_capacity(frames.len());
            for frame in frames {
                opened.push(self.enter(frame));
            }
            let (ran, broken, fault) = self.run_once(win, permit, cpu, chunk);
            while let Some(open) = opened.pop() {
                self.leave(open);
            }
            let ran = match ran {
                Ok(ran) => ran,
                Err(error) => return (Err(error), broken, fault),
            };
            total = total.saturating_add(ran.steps);
            if let Some(mut last) = self.observed.last_sample.take() {
                last.since = last.since.saturating_add(ran.steps);
                self.observed.last_sample = Some(last);
            }
            let more = broken.is_none() && matches!(ran.exit, Exit::Budget) && ran.steps >= chunk && total < budget;
            if !more {
                return (Ok(Ran { exit: ran.exit, steps: total }), broken, fault);
            }
        }
    }
}
