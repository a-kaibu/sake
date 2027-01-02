//! ゲートでの API の呼び出しと、kome からの出来事 (待機の完了、I/O、終了) の反映。

use sake_kernel32_core::exception::trap;
use sake_kernel32_core::exception::answers::Nested;
use sake_kernel32_core::thread::frames::Popping;
use sake_kernel32_core::thread::records::Finish;
use sake_kernel32_core::ticks::return_words_64;
use crate::win::error::Side;
use crate::win::report::{Progress, Refusal, Report};
use crate::end::Violation;
use crate::win::abi::{self, Guest};
use super::*;
use crate::win::callback::After;
use crate::win::leaf::{Finished, Loans};
mod settled;
mod release;
use release::ring;

#[cfg(kani)]
mod proofs;

/// 読み出しの終端から、ゲストに渡せるバイト列を取り出す。
fn completed_read_prefix(data: &[u8], done: u32, failed: bool) -> Result<Option<&[u8]>, End> {
    if failed {
        return Ok(None);
    }
    data.get(..crate::guest::host_len(done)).map(Some).ok_or(state("転送量より短い内容"))
}

/// RDTSC の刻みの周波数 (1 GHz)。実機の周波数は CPU ごとに違い、ゲームは時計と比べて測る (BGI は 1 秒の
/// timeGetTime の間の差を 1000000 で割って MHz にする) ので、決まった値を名乗る。
pub const TIME_STAMP_HZ: u64 = 1_000_000_000;

/// 時刻 `now` の RDTSC の値。
///
/// # 契約
/// - 後: kome の時刻のナノ秒 ([`TIME_STAMP_HZ`] が 1 GHz なので刻みの数と同じ。時刻とともに減らない) @kani(time_stamp_follows_the_clock) @test(sake::guests rdtsc::the_default_host_matches_windows)
#[must_use]
pub const fn time_stamp_count(now: kome::Instant) -> u64 {
    const PER_NANOSECOND: u64 = TIME_STAMP_HZ / 1_000_000_000;
    const _: () = assert!(PER_NANOSECOND == 1);
    now.nanos()
}

/// 一つの呼び出しで 32 ビットのスタックから読む語の数の上限: 戻り先と、引数ごとに二語のスロット。
const FRAME_WORDS: usize = api::MAX_ARGS * 2 + 1;

impl Windows {
    /// 裏のスレッドとして止まっていた `thread` を一件進める。
    pub(in crate::win) fn serve(&mut self, loans: &mut Loans<'_>, env: &mut Env<'_>, thread: ThreadId) -> Result<Reply, End> {
        self.served(loans, env, thread)?.ok_or(state("どの葉の DLL のものでもない裏のスレッド"))
    }

    /// 葉の DLL の裏のスレッド (音の通知・時計) を一件進める。`thread` がどの葉の DLL の裏のスレッドでもなければ `None`。
    fn served(&mut self, loans: &mut Loans<'_>, env: &mut Env<'_>, thread: ThreadId) -> Result<Option<Reply>, End> {
        for serve in self.core.leaves.hooks().filter_map(|hooks| hooks.serve) {
            if let Some(reply) = serve(loans, (&mut *self, &mut *env), thread)? {
                return Ok(Some(reply));
            }
        }
        Ok(None)
    }

    /// 実行器が境界の `addr` で止まった。関数を処理するか、スレッドを終わらせる。
    ///
    /// # 契約
    /// - 前: `thread` は境界の入口 `addr` で止まったスレッド @caller
    /// - 拒む: スレッドの状態が無い、無い import の入口、表に無い入口、または関数の処理・戻し・例外を扱えなければ `End`
    /// - 後: 入口でない番地なら access violation。スレッドの戻り先なら [`Windows::end_thread`]。知らせの入口なら知らせる関数を呼ぶ。呼び戻しの戻り先なら続きを扱う。関数なら引数を読んで処理し、その答えを反映する @test(sake::guests threadexit::the_default_host_matches_windows)
    /// - 失敗: 変えうる env, self — 関数の処理の途中で止まる。止めた実行は再開しない @test(an_unmappable_host_failure_stops_the_run)
    /// - 順序: 引数を読んでから関数を処理し、その答えを反映する @test(a_built_program_calls_functions_in_order)
    #[flux_rs::spec(fn(&mut Self, &mut Loans, &mut Env, ThreadId, u32) -> Result<(), End>)]
    pub fn gate(&mut self, loans: &mut Loans<'_>, env: &mut Env<'_>, thread: ThreadId, addr: u32) -> Result<(), End> {
        let target = self.target_at(addr).cloned();
        let cpu = self.core.threads.get(&thread).ok_or(state("スレッドの状態が無い"))?.cpu;
        let Some(target) = target else {
            // どの入口でもないアドレスへ飛んだ。そこに命令は無い。
            return self.raise(env, thread, violation(addr, Violation { addr, access: Touch::Execute }));
        };
        let spec = match target {
            GateTarget::ThreadReturn => {
                // 開始関数から戻った。最初のスレッド (実行ファイルの入口) も他のスレッドと同じで、残りの
                // スレッドがあればそのスレッドだけが終わる (guest/entryret.golden)。
                let code = cpu.reg(Reg::Eax);
                let frame = Frame { ret: addr, esp: cpu.reg(Reg::Esp) };
                let reply = self.end_thread(loans, env, thread, code)?;
                return self.reply(env, thread, frame, reply);
            }
            GateTarget::Attach => {
                // スレッドの初め: 知らせる関数を順に呼び、呼び終えたら開始関数へ移る (ESP は開始関数の
                // 戻り先と引数を指したまま)。
                let Some((start, reason)) = self.core.threads.get(&thread).and_then(|entry| entry.attach) else {
                    // ゲストがこの番地へ飛んだ (壊れた戻り番地など)。そこに命令は無い。
                    return self.raise(env, thread, violation(addr, Violation { addr, access: Touch::Execute }));
                };
                if let Some(reply) = self.loader_enter(env, thread, LoaderResume::Entry)? {
                    return self.reply(env, thread, Frame { ret: addr, esp: cpu.reg(Reg::Esp) }, reply);
                }
                self.core.threads.get_mut(&thread).ok_or(state("スレッドの状態が無い"))?.attach = None;
                let frame = Frame { ret: start, esp: cpu.reg(Reg::Esp) };
                let reply = self.notify(loans, env, thread, (reason, 0, After::Start))?;
                return self.reply(env, thread, frame, reply);
            }
            GateTarget::CallbackReturn => return self.callback_returned(loans, env, thread),
            GateTarget::ExceptionReturn => return self.exception_returned(env, thread, addr),
            GateTarget::NestedException => return self.nested_called(env, thread, addr, Nested::Exception),
            GateTarget::NestedUnwind => return self.nested_called(env, thread, addr, Nested::Unwind),
            GateTarget::BottomHandler => return self.bottom_called(env, thread, addr),
            GateTarget::GuardHandler => return self.guard_called(env, thread, addr),
            GateTarget::WaveService | GateTarget::TimerService => {
                // 戻る所の無いスレッド。待ちが解けたらまた入口から処理する。
                let frame = Frame { ret: addr, esp: cpu.reg(Reg::Esp) };
                let Some(reply) = self.served(loans, env, thread)? else {
                    return self.raise(env, thread, violation(addr, Violation { addr, access: Touch::Execute }));
                };
                return self.reply(env, thread, frame, reply);
            }
            GateTarget::Segmented => return self.resume16(env, api::At { thread, eip: addr }, cpu.reg(Reg::Eax)),
            GateTarget::Procedure(procedure) => return self.procedure16(env, api::At { thread, eip: addr }, procedure),
            GateTarget::WideReturn => return self.resume_wide(env, thread),
            GateTarget::PortableImport(_) | GateTarget::Unwinder(_) => return self.raise(env, thread, violation(addr, Violation { addr, access: Touch::Execute })),
            GateTarget::Missing { module, symbol } => {
                return Err(End::Unsupported(Unsupported::Import { module, symbol }));
            }
            GateTarget::Api(spec) => (spec, api::Form::Stdcall),
            GateTarget::PortableFrame(spec) => {
                // 答えは EDX:EAX で x64 へ返すので、EAX だけを書く戻り方でも上の半分が 0 になる。
                self.core.threads.get_mut(&thread).ok_or(state("スレッドの状態が無い"))?.cpu.set_reg(Reg::Edx, 0);
                (spec, api::Form::Slots)
            }
            GateTarget::Method(interface, slot) => (interface.method(slot).ok_or(state("インターフェイスの表に無い入口"))?, api::Form::Stdcall),
        };
        let (spec, form) = spec;
        let esp = Va::new(cpu.reg(Reg::Esp));
        let pushed = form.words(sake_win64::call::Arity { stack: spec.args, slots: spec.wide_args });
        let count = usize::from(pushed);
        // 戻り先と引数を一度に読む。
        let mut words = [[0u8; 4]; FRAME_WORDS];
        let frame_words = words.get_mut(..count.saturating_add(1)).ok_or(state("引数の数"))?;
        if let Err(fault) = abi::read_into(self.core.process, env, esp, frame_words.as_flattened_mut()).or_fault()? {
            return self.raise(env, thread, access_violation(addr, fault));
        }
        let words = words.map(u32::from_le_bytes);
        let ret = words.first().copied().ok_or(state("戻り先"))?;
        let frame = Frame { ret, esp: Popping { esp: esp.get(), words: u32::from(pushed) }.esp() };
        let call = api::Call { thread, eip: addr, args: words.get(1..count.saturating_add(1)).ok_or(state("引数の数"))?, api: spec, form };
        self.core.deeds.join(spec.deeds);
        let reply = (spec.call.0)(loans, self, env, &call)?;
        for socket in self.core.handles.take_dropped() {
            let bells = loans.socket_dropped(self.core.process, socket);
            ring(env, &bells)?;
        }
        self.reply(env, thread, frame, reply)?;
        self.deliver_stirred(loans, env)
    }

    /// 関数から `value` を返して、スレッドを実行待ちへ戻す。
    #[flux_rs::spec(fn(&mut Self, &mut Env, ThreadId, Frame, u32) -> Result<(), End>)]
    pub(super) fn resume(&mut self, env: &mut Env<'_>, thread: ThreadId, frame: Frame, value: u32) -> Result<(), End> {
        let cpu = &mut self.core.threads.get_mut(&thread).ok_or(state("スレッドの状態が無い"))?.cpu;
        cpu.set_reg(Reg::Eax, value);
        cpu.set_reg(Reg::Esp, frame.esp);
        cpu.eip = frame.ret;
        env.kernel.continue_thread(thread)?;
        Ok(())
    }

    /// x86 の整数の戻り値を EDX:EAX に書き、スレッドを実行待ちへ戻す。
    #[flux_rs::spec(fn(&mut Self, &mut Env, ThreadId, Frame, u64) -> Result<(), End>)]
    pub(super) fn resume64(&mut self, env: &mut Env<'_>, thread: ThreadId, frame: Frame, value: u64) -> Result<(), End> {
        let (low, high) = return_words_64(value);
        self.answering_long(thread, value);
        let cpu = &mut self.core.threads.get_mut(&thread).ok_or(state("スレッドの状態が無い"))?.cpu;
        cpu.set_reg(Reg::Edx, high);
        self.resume(env, thread, frame, low)
    }

    /// 単精度の戻り値を ST(0) に積み、スレッドを実行待ちへ戻す。
    ///
    /// # 契約
    /// - 拒む: スレッドの状態が無い、またはスレッドを続けられなければ `End`
    /// - 後: `bits` を FLD m32 と同じく ST(0) へ積み、ESP と EIP を枠 `frame` にして、スレッドを実行待ちへ戻す (float を返す関数は EAX を約束しない)。隠していない x87 の例外が待っていれば、FLD と同じ例外を上げる @test(sake::guests dwformat::the_default_host_matches_windows) @test(sake::guests dwparams::the_default_host_matches_windows) @test(sake::guests d2dmath::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, &mut Env, ThreadId, Frame, u32) -> Result<(), End>)]
    pub(super) fn resume_single(&mut self, env: &mut Env<'_>, thread: ThreadId, frame: Frame, bits: u32) -> Result<(), End> {
        let (wide, cpu) = (self.single_to_wide(thread, bits), &mut self.core.threads.get_mut(&thread).ok_or(state("スレッドの状態が無い"))?.cpu);
        let loaded = if wide { Ok(()) } else { sake_cpu::exec::load_single(cpu, bits) };
        let (eax, eip, mxcsr) = (cpu.reg(Reg::Eax), cpu.eip, cpu.sse.mxcsr());
        match loaded {
            Ok(()) => self.resume(env, thread, frame, eax),
            Err(sake_cpu::exec::Exit::Trap(trap)) => self.raise(env, thread, crate::run::exception(trap::Stopped { eip, trap, mxcsr })?),
            Err(sake_cpu::exec::Exit::Budget | sake_cpu::exec::Exit::Gate(_) | sake_cpu::exec::Exit::Fault(_) | sake_cpu::exec::Exit::Unsupported(_) | sake_cpu::exec::Exit::TimeStamp | sake_cpu::exec::Exit::LoadSegment(_)) => Err(state("戻り値を積めない")),
        }
    }

    /// スレッド `thread` が RDTSC に当たった (CPU は命令の前の状態)。時刻の刻みの数を EDX:EAX に書いて次の命令へ進める。
    ///
    /// # 契約
    /// - 拒む: スレッドの状態が無い、またはスレッドを続けられなければ `End`
    /// - 後: EDX:EAX を kome の時刻のナノ秒 ([`TIME_STAMP_HZ`] の 1 GHz で刻む数。時刻とともに減らない)、EIP を RDTSC の次 (2 バイト先) にして実行待ちへ戻す @test(sake::guests rdtsc::the_default_host_matches_windows)
    /// - 失敗: 変えうる env, self — レジスタを書いた後でスレッドを続けられずに止まる @test(sake::guests rdtsc::the_default_host_matches_windows)
    pub fn time_stamp(&mut self, env: &mut Env<'_>, thread: ThreadId) -> Result<(), End> {
        let cpu = self.core.threads.get(&thread).ok_or(state("スレッドの状態が無い"))?.cpu;
        let frame = Frame { ret: cpu.eip.wrapping_add(2), esp: cpu.reg(Reg::Esp) };
        self.resume64(env, thread, frame, time_stamp_count(env.kernel.now()))
    }

    /// 葉の DLL `dll` の、ファイル全体の読み込みの続き。
    fn leaf_reads(&self, dll: api::Dll) -> Result<super::leaf::Reads, End> {
        self.core.leaves.get(dll).and_then(|leaf| leaf.reads).ok_or(state("読み込みの続きの無い葉の DLL"))
    }

    /// 葉の DLL `dll` の、待ちの続き。
    fn leaf_waits(&self, dll: api::Dll) -> Result<super::leaf::Waits, End> {
        self.core.leaves.get(dll).and_then(|leaf| leaf.hooks.waits).ok_or(state("待ちの続きの無い葉の DLL"))
    }
}

