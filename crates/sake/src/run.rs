//! 実行統括: kome の Effect、ホストの完了、実行器の停止を受け取り、次の操作を選ぶ。
//!
//! 一つの実行は、一つの `Kernel` と一つの Windows プロセスを持つ。実行器は一つの worker として
//! 実行権を借りて命令を実行し、止まった理由に応じて互換層を呼ぶ。実行できるスレッドが無ければ、
//! kome の期限とホストの完了のうち早い方まで時計を進める。

use std::collections::BTreeMap;

use kome::{
    Budget, Completion, CompletionKind, Effect, Error, Instant, InstanceId, IoId, IoOutcome, IoSettled, Kernel,
    Limits, Refusal, RunPermit, Stop, ThreadFate, WorkerId,
};
use sake_cpu::Cpu;
use sake_cpu::exec::{self, Exit, Gate, MemFault, Ran};
use sake_cpu::inst::Trap;

use crate::end::{Broken, End, Exception, Unsupported};
use crate::guest::len64;
use crate::host::{Finished, Host, Output, Ticket, Transfer};
use crate::mem::{Backings, Memory};
use crate::pe;
use crate::win::error::{
    STATUS_ACCESS_VIOLATION, STATUS_BREAKPOINT, STATUS_ILLEGAL_INSTRUCTION, STATUS_INTEGER_DIVIDE_BY_ZERO,
    STATUS_INTEGER_OVERFLOW, STATUS_PRIVILEGED_INSTRUCTION, STATUS_SINGLE_STEP,
};
use crate::win::{Env, GATE_FIRST, GATE_LAST, Outgoing, Windows};

/// 実行の設定。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Options {
    /// 実行する命令の数の上限。超えたら [`End::StepLimit`] で止める。
    pub step_limit: u64,
    /// kome の資源の上限。一度に実行権を借りて実行する命令の数 (`quantum`) もここで決める。
    pub limits: Limits,
    /// 音の出力装置 (ゲストの waveOutGetNumDevs と waveOutOpen が見る)。
    pub speakers: Speakers,
}

/// ゲストから見える音の出力装置。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Speakers {
    /// 仮想の装置が一つ (鳴らした音はホストの Speaker へ渡す)。
    #[default]
    Virtual,
    /// 装置が無い (音の装置の無い機械。CI の Windows 実機と同じ)。
    None,
}

impl Speakers {
    /// 記録の形の名前。
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Speakers::Virtual => "virtual",
            Speakers::None => "none",
        }
    }

    /// 記録の形の名前から。
    #[must_use]
    pub fn from_name(name: &str) -> Option<Speakers> {
        [Speakers::Virtual, Speakers::None].into_iter().find(|speakers| speakers.name() == name)
    }
}

impl Default for Options {
    fn default() -> Options {
        Options { step_limit: 1_000_000_000, limits: Limits::DEFAULT, speakers: Speakers::Virtual }
    }
}

/// 実行の結果。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Outcome {
    /// 終わり方。
    pub end: End,
    /// 実行した命令の数。
    pub steps: u64,
    /// 終わったときの仮想時刻。
    pub time: Instant,
    /// ゲストのメモリの実体の内容が、同時に最も多く占めたバイト数 (メモリの予算の guest)。
    pub peak_guest_bytes: u64,
}

const WORKER: WorkerId = WorkerId::new(0);
const INSTANCE: InstanceId = InstanceId::new(1);
const GATE: Gate = Gate { first: GATE_FIRST, last: GATE_LAST };

/// ホストへ出している要求。記憶域の転送は要求より短く終わることがあり (POSIX の read と同じ)、
/// その場合は続きを出す。Windows のファイルへの同期の読み書きは、終端 (または失敗) まで
/// 要求の全体を転送するからである。
#[derive(Debug)]
struct InFlight {
    transfer: Transfer,
    /// いま出している転送の番号。
    part: u32,
    /// 転送し終えたバイト数。
    done: u64,
    /// 読んだ内容。
    data: Vec<u8>,
    /// 取消を求められた。続きは出さない。
    cancel: bool,
}

impl InFlight {
    fn total(&self) -> u64 {
        match &self.transfer {
            Transfer::Read { len, .. } => u64::from(*len),
            Transfer::Write { data, .. } => len64(data.len()),
        }
    }

    /// 転送し終えた部分の後の続き。
    fn rest(&self) -> Option<Transfer> {
        match &self.transfer {
            Transfer::Read { file, offset, len } => Some(Transfer::Read {
                file: *file,
                offset: offset.checked_add(self.done)?,
                len: len.checked_sub(u32::try_from(self.done).ok()?)?,
            }),
            Transfer::Write { file, offset, data } => Some(Transfer::Write {
                file: *file,
                offset: offset.checked_add(self.done)?,
                data: data.get(usize::try_from(self.done).ok()?..)?.to_vec(),
            }),
        }
    }
}

/// 命令を実行するもの: 参照実行器 ([`Reference`]) か、翻訳したコードを動かす統括
/// (`sake_wasm::dispatch::Translator`)。どちらも [`exec::run`] と同じ契約で止まる。
pub trait Executor {
    /// `cpu` を `memory` の上で、境界 `gate` に入るか `budget` 個の命令を実行するまで進める。
    ///
    /// # Errors
    ///
    /// 実行器そのものの障害 (生成したコードや Wasm の実行器の誤り)。
    fn run(&mut self, cpu: &mut Cpu, memory: &mut Memory<'_>, gate: Gate, budget: u64) -> Result<Ran, &'static str>;
}

/// 参照実行器 ([`exec::run`])。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Reference;

impl Executor for Reference {
    fn run(&mut self, cpu: &mut Cpu, memory: &mut Memory<'_>, gate: Gate, budget: u64) -> Result<Ran, &'static str> {
        Ok(exec::run(cpu, memory, Some(gate), budget))
    }
}

impl<E, M> Executor for sake_wasm::dispatch::Translator<E, M>
where
    E: for<'a> sake_wasm::dispatch::Engine<Memory<'a>, Module = M>,
{
    fn run(&mut self, cpu: &mut Cpu, memory: &mut Memory<'_>, gate: Gate, budget: u64) -> Result<Ran, &'static str> {
        use sake_wasm::dispatch::Broken as Jit;
        sake_wasm::dispatch::Translator::run(self, cpu, memory, Some(gate), budget).map_err(|broken| match broken {
            Jit::Engine(_) => "Wasm の実行器が失敗した",
            Jit::Code(_) => "生成したコードが知らない理由で返った",
            Jit::Trap(_, _) => "生成したコードが知らないトラップを返した",
            Jit::NoFault => "生成したコードが失敗したアクセス無しに Fault で返った",
            Jit::Overrun => "生成したコードが実行量より多く実行した",
        })
    }
}

/// 一つの実行。
struct Runtime<'h, H: Host> {
    kernel: Kernel,
    backings: Backings,
    host: &'h mut H,
    executor: &'h mut dyn Executor,
    outgoing: BTreeMap<IoId, Outgoing>,
    /// 互換層が鳴らし、まだホストへ渡していない音。
    outputs: Vec<Output>,
    in_flight: BTreeMap<IoId, InFlight>,
    /// kome の時刻がホストの時刻に追いついていない (期限が一度に処理しきれなかった)。
    behind: bool,
    steps: u64,
    options: Options,
}

/// 実行ファイル `exe` を `host` の上で、終わるまで実行する。
pub fn run<H: Host>(host: &mut H, exe: &[u8], options: Options) -> Outcome {
    run_with(host, &mut Reference, exe, options)
}

/// [`run`] と同じく実行し、命令は `executor` で実行する。
pub fn run_with<H: Host>(host: &mut H, executor: &mut dyn Executor, exe: &[u8], options: Options) -> Outcome {
    let image = match pe::parse(exe) {
        Ok(image) => image,
        Err(pe::PeError::Unsupported(feature)) => return early(host, End::Unsupported(Unsupported::Image(feature))),
        Err(error @ (pe::PeError::Truncated(_) | pe::PeError::Malformed(_))) => return early(host, End::BadImage(error)),
    };
    let kernel = match Kernel::new(INSTANCE, options.limits) {
        Ok(kernel) => kernel,
        Err(error) => return early(host, End::from(error)),
    };
    let mut runtime = Runtime { kernel, backings: Backings::default(), host, executor, outgoing: BTreeMap::new(), outputs: Vec::new(), in_flight: BTreeMap::new(), behind: false, steps: 0, options };
    let end = runtime.start(&image).and_then(|mut win| runtime.drive(&mut win));
    let end = match end {
        Ok(end) | Err(end) => end,
    };
    for output in runtime.outputs.drain(..) {
        crate::host::deliver(runtime.host, output);
    }
    Outcome { end, steps: runtime.steps, time: runtime.kernel.now(), peak_guest_bytes: runtime.backings.peak_bytes() }
}

fn early<H: Host>(host: &mut H, end: End) -> Outcome {
    Outcome { end, steps: 0, time: host.now(), peak_guest_bytes: 0 }
}

/// 実行器の停止を、ゲストの中の例外にする。対応範囲に無いものは `Err`。
fn exception(eip: u32, trap: Trap) -> Result<Exception, End> {
    let code = match trap {
        Trap::DivideError(sake_cpu::alu::DivideError::ByZero) => STATUS_INTEGER_DIVIDE_BY_ZERO,
        Trap::DivideError(sake_cpu::alu::DivideError::Overflow) | Trap::Overflow => STATUS_INTEGER_OVERFLOW,
        Trap::InvalidOpcode => STATUS_ILLEGAL_INSTRUCTION,
        Trap::Privileged => STATUS_PRIVILEGED_INSTRUCTION,
        Trap::Breakpoint => STATUS_BREAKPOINT,
        Trap::SingleStep => STATUS_SINGLE_STEP,
        Trap::Interrupt(vector) => return Err(End::Unsupported(Unsupported::Interrupt(vector))),
        Trap::TooLong => return Err(End::Unsupported(Unsupported::Instruction { eip, bytes: Vec::new() })),
    };
    Ok(Exception { code, eip, address: None })
}

impl<H: Host> Runtime<'_, H> {
    fn env(&mut self) -> Env<'_> {
        Env { kernel: &mut self.kernel, backings: &mut self.backings, storage: &mut *self.host, outgoing: &mut self.outgoing, outputs: &mut self.outputs }
    }

    /// kome の時刻をホストの時刻まで進める。期限が残れば、Effect を処理してから続きを進める。
    fn advance(&mut self) -> Result<(), End> {
        let now = self.host.now();
        self.behind = self.kernel.advance(now)?.more();
        Ok(())
    }

    fn start(&mut self, image: &pe::Image) -> Result<Windows, End> {
        self.advance()?;
        let speakers = self.options.speakers;
        Windows::start(&mut self.env(), image, speakers)
    }

    /// 終わるまで回す。
    fn drive(&mut self, win: &mut Windows) -> Result<End, End> {
        loop {
            for output in self.outputs.drain(..) {
                crate::host::deliver(self.host, output);
            }
            if let Some(end) = self.drain(win)? {
                return Ok(end);
            }
            self.collect(win)?;
            self.inputs(win)?;
            if self.kernel.pending_effects() > 0 {
                continue;
            }
            if self.behind {
                self.advance()?;
                continue;
            }
            if self.host.halted() {
                return Ok(End::Halted);
            }
            if self.steps >= self.options.step_limit {
                return Ok(End::StepLimit);
            }
            match self.kernel.grant(WORKER)? {
                Some(permit) => self.slice(win, permit)?,
                None => {
                    if !self.idle()? {
                        return Ok(End::Hung);
                    }
                }
            }
        }
    }

    /// kome の Effect を全て処理する。プロセスが回収されたら終わり方を返す。
    fn drain(&mut self, win: &mut Windows) -> Result<Option<End>, End> {
        while let Some(effect) = self.kernel.poll_effect() {
            match effect {
                // 実行器は実行権を返してから互換層を呼ぶので、中断を求められる実行は残っていない。
                Effect::Interrupt { .. } | Effect::ObjectReclaimed { .. } => {}
                Effect::WaitDone { thread, outcome } => win.wait_done(&mut self.env(), thread, outcome)?,
                Effect::ThreadExited { thread, code, process: _ } => win.thread_exited(&mut self.env(), thread, code)?,
                Effect::ProcessExited { code, process: _ } => win.process_exited(&mut self.env(), code)?,
                Effect::ProcessReclaimed { process: _ } => return self.finish(win).map(Some),
                Effect::BackingReclaimed { backing } => {
                    if !self.backings.remove(backing) {
                        return Err(End::Broken(Broken::State("内容の無い実体が解放された")));
                    }
                }
                Effect::IoSubmit { io } => self.submit(win, io)?,
                Effect::IoCancel { io } => {
                    // コンソールへの出力は受け付けた時点で終えているので、取り消すものが無い。
                    if let Some(entry) = self.in_flight.get_mut(&io) {
                        entry.cancel = true;
                        let now = self.host.now();
                        self.host.cancel(io, now);
                    }
                }
            }
        }
        Ok(None)
    }

    /// 要求の中身をホストへ渡す。コンソールへの出力は、その場で終える。
    fn submit(&mut self, win: &mut Windows, io: IoId) -> Result<(), End> {
        let outgoing = self.outgoing.remove(&io).ok_or(End::Broken(Broken::State("中身の無い要求")))?;
        match outgoing {
            Outgoing::Storage(transfer) => {
                let now = self.host.now();
                self.host.submit(Ticket { io, part: 0 }, transfer.clone(), now);
                self.in_flight.insert(io, InFlight { transfer, part: 0, done: 0, data: Vec::new(), cancel: false });
                Ok(())
            }
            Outgoing::Console { stream, data } => {
                self.host.write(stream, &data).map_err(End::Host)?;
                self.settle(win, io, IoOutcome::Done { transferred: len64(data.len()) }, &[])
            }
        }
    }

    /// ホストから終端した要求を受け取る。
    fn collect(&mut self, win: &mut Windows) -> Result<(), End> {
        let now = self.host.now();
        while let Some(finished) = self.host.poll(now) {
            self.finished(win, finished)?;
        }
        Ok(())
    }

    /// ホストから届いた入力を、届いた順に互換層へ渡す。
    fn inputs(&mut self, win: &mut Windows) -> Result<(), End> {
        let now = self.host.now();
        while let Some(event) = self.host.input(now) {
            crate::win::user::input::inject(win, &mut self.env(), event)?;
        }
        Ok(())
    }

    /// 転送が一つ終わった。要求の全体が終わったら終端させ、短ければ続きを出す。
    fn finished(&mut self, win: &mut Windows, finished: Finished) -> Result<(), End> {
        let Finished { ticket, outcome, data } = finished;
        // 終端させた後の通知、前の転送の通知は、ホストの重複として捨てる。
        let Some(entry) = self.in_flight.get_mut(&ticket.io).filter(|entry| entry.part == ticket.part) else { return Ok(()) };
        let total = match outcome {
            IoOutcome::Done { transferred } => {
                let bytes = data.get(..usize::try_from(transferred).unwrap_or(usize::MAX)).unwrap_or(&data);
                entry.data.extend_from_slice(bytes);
                entry.done = entry.done.saturating_add(transferred).min(entry.total());
                if transferred > 0 && entry.done < entry.total() && !entry.cancel {
                    let rest = entry.rest().ok_or(End::Broken(Broken::State("続きの転送を作れない")))?;
                    entry.part = entry.part.saturating_add(1);
                    let next = Ticket { io: ticket.io, part: entry.part };
                    let now = self.host.now();
                    self.host.submit(next, rest, now);
                    return Ok(());
                }
                IoOutcome::Done { transferred: entry.done }
            }
            IoOutcome::Failed { error, transferred } => IoOutcome::Failed { error, transferred: entry.done.saturating_add(transferred) },
            IoOutcome::Cancelled { transferred } => IoOutcome::Cancelled { transferred: entry.done.saturating_add(transferred) },
        };
        let entry = self.in_flight.remove(&ticket.io).ok_or(End::Broken(Broken::State("転送の記録が消えた")))?;
        self.settle(win, ticket.io, total, &entry.data)
    }

    /// 要求の終端を kome へ伝え、ゲストから見える結果を書いてから公開する。
    fn settle(&mut self, win: &mut Windows, io: IoId, outcome: IoOutcome, data: &[u8]) -> Result<(), End> {
        let completion = Completion::new(INSTANCE, CompletionKind::Io { io, outcome });
        match self.kernel.complete(completion) {
            Ok(IoSettled::Held(outcome)) => {
                if win.waiting_on(io) {
                    win.io_settled(&mut self.env(), io, outcome, data)?;
                    self.kernel.publish_io(io)?;
                } else {
                    // 待っていたスレッドは既に終わった。結果を見る者はいない。
                    self.kernel.release_io(io)?;
                }
                Ok(())
            }
            Ok(IoSettled::Orphaned(_)) => Ok(()),
            // 二度目の完了、回収した後の完了は、ホストの重複として捨てる。
            Err(Error::Refused(Refusal::IoSettled) | Error::Stale(_)) => Ok(()),
            Err(error) => Err(End::from(error)),
        }
    }

    /// 実行権を借りて命令を実行し、止まった理由を処理する。
    fn slice(&mut self, win: &mut Windows, permit: RunPermit) -> Result<(), End> {
        let thread = permit.thread();
        let mut cpu = win.cpu(thread).ok_or(End::Broken(Broken::State("実行権を得たスレッドの状態が無い")))?;
        let budget = permit.budget().get().min(self.options.step_limit.saturating_sub(self.steps));
        let (ran, broken, fault) = {
            let mut memory = Memory::new(&self.kernel, win.process(), &mut self.backings);
            let ran = self.executor.run(&mut cpu, &mut memory, GATE, budget);
            (ran, memory.broken(), memory.fault())
        };
        let ran = ran.map_err(|broken| End::Broken(Broken::Executor(broken)))?;
        if let Some(broken) = broken {
            return Err(End::Broken(Broken::Memory(broken)));
        }
        self.steps = self.steps.saturating_add(ran.steps);
        self.host.ran(ran.steps);
        win.set_cpu(thread, cpu)?;
        let stop = match ran.exit {
            // 貸した量を使い切った。手前で止めたのは実行の手数の上限 (Options::step_limit) で、
            // そのときは実行を譲ったとして返す (実行はこの後 StepLimit で終わる)。
            Exit::Budget if ran.steps >= permit.budget().get() => Stop::BudgetExhausted,
            Exit::Budget => Stop::Yielded,
            Exit::Fault(_) => Stop::Fault(fault.ok_or(End::Broken(Broken::State("メモリの失敗の理由が無い")))?),
            Exit::Gate(_) | Exit::Trap(_) | Exit::Unsupported(_) => Stop::Trap,
        };
        // 実行インスタンスは一つだけなので、拒否はランタイムの障害である。実行を止めるので、
        // 拒否された実行権は取り戻さない。
        let fate = self
            .kernel
            .relinquish(permit, stop, Budget::new(ran.steps))
            .map_err(|refused| End::Broken(Broken::Kernel(refused.error())))?;
        self.advance()?;
        match fate {
            ThreadFate::Ready | ThreadFate::Exited(_) => return Ok(()),
            ThreadFate::Servicing => {}
        }
        let mut env = self.env();
        match ran.exit {
            Exit::Budget => Err(End::Broken(Broken::State("使い切った実行がサービス中になった"))),
            Exit::Gate(addr) => win.gate(&mut env, thread, addr),
            Exit::Fault(MemFault { addr, access: _, cause: _ }) => {
                win.raise(&mut env, thread, Exception { code: STATUS_ACCESS_VIOLATION, eip: cpu.eip, address: Some(addr) })
            }
            Exit::Trap(trap) => win.raise(&mut env, thread, exception(cpu.eip, trap)?),
            Exit::Unsupported(unsupported) => {
                let bytes = unsupported.bytes.get(..usize::from(unsupported.len)).unwrap_or(&unsupported.bytes).to_vec();
                Err(End::Unsupported(Unsupported::Instruction { eip: unsupported.eip, bytes }))
            }
        }
    }

    /// 実行できるスレッドが無い。次の出来事まで時計を進める。出来事が無ければ `false`。
    fn idle(&mut self) -> Result<bool, End> {
        let candidates = [self.kernel.next_deadline(), self.host.next_ready(), self.host.next_input()];
        let Some(next) = candidates.into_iter().flatten().min() else { return Ok(false) };
        self.host.sleep_until(next);
        self.advance()?;
        Ok(true)
    }

    /// プロセスが回収された。資源が残っていないことを確かめて、終わり方を返す。
    fn finish(&mut self, win: &Windows) -> Result<End, End> {
        // 解放の知らせを全て受け取ってから数える。
        while let Some(effect) = self.kernel.poll_effect() {
            match effect {
                Effect::BackingReclaimed { backing } => {
                    self.backings.remove(backing);
                }
                Effect::ObjectReclaimed { .. } => {}
                Effect::Interrupt { .. }
                | Effect::WaitDone { .. }
                | Effect::ThreadExited { .. }
                | Effect::ProcessExited { .. }
                | Effect::ProcessReclaimed { .. }
                | Effect::IoSubmit { .. }
                | Effect::IoCancel { .. } => return Err(End::Broken(Broken::State("回収の後の知らせ"))),
            }
        }
        let census = self.kernel.census();
        let clean = census.processes() == 0
            && census.threads() == 0
            && census.objects() == 0
            && census.backings() == 0
            && census.timers() == 0
            && census.ios() == 0;
        if !clean || !self.backings.is_empty() || !self.outgoing.is_empty() || !self.in_flight.is_empty() || win.open_handles() != 0 {
            return Err(End::Broken(Broken::Leak));
        }
        let code = win.exit_code().ok_or(End::Broken(Broken::State("終了コードの無い回収")))?;
        Ok(End::Exited { code, exception: win.exception() })
    }
}
