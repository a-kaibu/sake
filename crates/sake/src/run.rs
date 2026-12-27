//! 実行統括: kome の Effect、ホストの完了、実行器の停止を受け取り、次の操作を選ぶ。
//!
//! 一つの実行は、一つの `Kernel` と一つの Windows プロセスを持つ。実行器は一つの worker として
//! 実行権を借りて命令を実行し、止まった理由に応じて互換層を呼ぶ。実行できるスレッドが無ければ、
//! kome の期限とホストの完了のうち早い方まで時計を進める。

use std::collections::VecDeque;
use std::num::NonZeroUsize;

use kome::{Budget, Effect, Instant, InstanceId, Kernel, RunPermit, SignalOp, Stop, ThreadFate, Timekeeper, WorkerId};
use sake_cpu::exec::{Exit, Gate};
use sake_cpu::f80::Exceptions;
use sake_cpu::fpu::FloatPending;
use sake_cpu::inst::Trap;

use crate::end::{Broken, Detail, End, Exception, Touch, Unsupported, Violation};
use crate::host::{Host, InputEvent, Output, Ready, Written};
use crate::mem::Backings;
use crate::pe;
use crate::win::error::{
    STATUS_ACCESS_VIOLATION, STATUS_BREAKPOINT, STATUS_FLOAT_DIVIDE_BY_ZERO,
    STATUS_FLOAT_INEXACT_RESULT, STATUS_FLOAT_INVALID_OPERATION, STATUS_FLOAT_MULTIPLE_FAULTS, STATUS_FLOAT_MULTIPLE_TRAPS,
    STATUS_FLOAT_OVERFLOW, STATUS_FLOAT_STACK_CHECK, STATUS_FLOAT_UNDERFLOW, STATUS_ILLEGAL_INSTRUCTION, STATUS_INTEGER_DIVIDE_BY_ZERO, STATUS_INTEGER_OVERFLOW,
    STATUS_PRIVILEGED_INSTRUCTION, STATUS_SINGLE_STEP,
};
use crate::win::gui;
use crate::win::leaf::{Bell, Leaves, Loans};
use crate::win::{Env, GATE_FIRST, GATE_LAST, Executable, Windows};
use sake_meter::{Frame, KomeOp, Phase};

mod drain;
mod flight;
mod io;
mod metered;
mod observe;
mod options;
mod sample;
mod segmented;
mod slice;
mod saved;
mod standing;
mod state;
mod wide;

pub use sake_core::exec::{Executor, Metered, Reference, WideExecutor};
pub use self::saved::{Unopened, Unsaved, saved_shape};
pub use self::slice::{Feed, Pause, Requests, Slice, Wait};
pub use self::options::{Arguments, DEFAULT_NAME, ExeName, FontList, Library, MachineFont, Options, Outcome, Program, Speakers, Stdin, CodePage, Screen, PopupMenus, join_arguments};
use self::state::State;

/// 次の出来事を待った結果。
enum Idle {
    /// 時計を進めた。
    Advanced,
    /// 待たずに返す。
    Until {
        /// 次の出来事の時刻 (分からなければ `None`)。
        at: Option<Instant>,
        /// 終端の時刻の分からない要求があるか。
        host: Requests,
    },
    /// 待つ出来事が無い。
    Nothing,
}

const WORKER: WorkerId = WorkerId::new(0);
const GATE: Option<Gate> = Some(Gate { first: GATE_FIRST, last: GATE_LAST });
/// 実行権を返すたびには時計を読まず、この数の命令を実行するごとに読む ([`Runtime::advance_when_due`])。
/// 最適化の段の実行で 1 ミリ秒に満たない量 (遅い参照実行でも数ミリ秒で、Windows の GetTickCount の刻み
/// 15.6 ミリ秒より細かい)。
const CLOCK_STEPS: u64 = 1 << 16;

/// 一つの実行。ホスト `H` と実行器 `X` を持つ ([`run_program`] は借りたものを、
/// [`crate::session::Session`] は渡されたものを持つ)。
pub(crate) struct Runtime<H: Host, X: Executor, L: Leaves> {
    kernel: Kernel,
    /// kome の時刻を進める権利。持つのは実行統括だけで、互換層へ貸す環境 ([`Env`]) には渡さない。進めるのは
    /// [`Runtime::advance`] だけで、期限を処理し終えるまで繰り返すので、区切りの途中の状態 (過ぎた期限の一部
    /// だけを処理した状態) を互換層が見ることも、互換層が時刻を進めることも、型の上で無い (レビュー ada52fb7 §1 P1)。
    keeper: Timekeeper,
    /// この実行の識別 ([`crate::host::Control::begin`])。kome の資源と I/O 要求の発行元。
    instance: InstanceId,
    backings: Backings,
    /// メモリの内容を置く領域 (実行器が作る。実体の位置は `backings` が決める)。
    region: X::Region,
    host: H,
    executor: X,
    /// 葉の DLL の状態。
    leaves: L,
    /// 保存する、実行の途中の状態。
    state: State,
    /// 互換層が出し、まだ渡し先へ移していない出力。
    outputs: Vec<Output>,
    /// 渡し方が [`Delivery::Hold`] のとき、取り出されるのを待つ出力。
    held: VecDeque<Output>,
    delivery: Delivery,
    /// プロファイラーの標本が戻り先を探す、置いたイメージの基底と大きさ (数が変わったら読み直す)。
    images: Vec<(u32, u32)>,
    /// 時系列の計測の途中の状態 ([`Executor::METERED`] が偽なら使わない)。
    observed: observe::Observed,
}

/// 出力の渡し方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Delivery {
    /// 出るたびにホスト ([`crate::host::Speaker`]・[`crate::host::Screen`]) へ渡す。
    Host,
    /// 取り出されるまで持つ。この数だけ溜まったら、実行を進めずに [`Pause::Backlog`] で返す。
    Hold(NonZeroUsize),
}

/// 実行統括が止まった理由。
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Next {
    /// まだ終わっていない。
    Paused(Pause),
    /// 終わった。
    Ended(End),
}

/// 葉の DLL を渡されて、プログラムを終わるまで実行できるホスト。
///
/// 実行統括と互換層はホストと実行器の型ごとに作られる。試験の数だけある実行ファイルが作り直さず、葉の DLL を直しても作り直さないよう、
/// 試験のホストの crate が型の引数の無い [`run_program`] を一つだけ作る。
pub trait Drives {
    /// `program` を、葉の DLL `leaves` を入れて、参照実行器で終わるまで実行する ([`run_program`] と同じ)。
    fn drive(&mut self, leaves: &mut dyn Leaves, program: Program<'_>, options: Options) -> Outcome;
}

/// プログラム `program` を `host` の上で、葉の DLL `leaves` を入れて、終わるまで実行する。import は同じ所の DLL (`program.libraries`) からも探す。
///
/// # 契約
/// - 後: 起動し、終わるまで区切らずに回し、終わり方に依らずホストの資源を返してから結果を返す @test(sake::headless the_default_host_matches_windows)
/// - 変える: executor, host
/// - 順序: 終えてからホストの資源を返し、出力を渡してから結果を返す @test(a_host_failure_and_a_hang_return_every_host_file)
pub fn run_program<L: Leaves, H: Host, X: Executor>(leaves: L, host: &mut H, executor: &mut X, program: Program<'_>, options: Options) -> Outcome {
    let whole = Slice { steps: u64::MAX, wait: Wait::Sleep };
    let stopped = match Runtime::launch(leaves, host, executor, program, options, Delivery::Host) {
        Ok((mut runtime, mut win)) => loop {
            match runtime.pump(&mut win, whole) {
                Ok(Next::Paused(_)) => {}
                Ok(Next::Ended(end)) | Err(end) => break runtime.stop(&mut win, end),
            }
        },
        Err(stopped) => stopped,
    };
    stopped.outcome
}

/// 区切りの間に、機械の外との通信を運ぶ呼ぶ側。外から届くものは時刻が決まっていないので、記録と再生には使わない。
pub trait Courier<L> {
    /// 運べるものを一回運び、起こすスレッドの鈴を返す。何も運べなければ空。
    ///
    /// # Errors
    /// 通信の表の食い違いなら `End`。
    fn carry(&mut self, leaves: &mut L) -> Result<Vec<Bell>, End>;
    /// 外の返事を待てば、実行が進みうるか。
    fn awaiting(&mut self, leaves: &mut L) -> bool;
    /// ゲストが終わった後、送り終えていない内容を運び切る。
    ///
    /// # Errors
    /// 通信の表の食い違いなら `End`。
    fn drain(&mut self, leaves: &mut L) -> Result<(), End>;
}

/// 通信を運ぶ区切りの命令の数。
const CARRIED_SLICE: u64 = 1_000_000;
/// 外の返事を待つ間、次に見るまで眠る長さ (ナノ秒)。
const CARRIED_NAP: u64 = 1_000_000;

/// [`run_program`] と同じく実行し、区切りごとに `courier` が外との通信を運ぶ。
pub fn run_carried<L: Leaves, H: Host, X: Executor, C: Courier<L>>(leaves: L, host: &mut H, executor: &mut X, program: Program<'_>, options: Options, courier: &mut C) -> Outcome {
    let stopped = match Runtime::launch(leaves, host, executor, program, options, Delivery::Host) {
        Ok((mut runtime, mut win)) => loop {
            match runtime.carried(&mut win, courier) {
                Ok(None) => {}
                Ok(Some(end)) | Err(end) => {
                    // (送り残しを運べなかったことは、終わり方を変える)
                    let (mut stopped, mut leaves) = runtime.stop_keeping(&mut win, end);
                    if let Err(end) = courier.drain(&mut leaves) {
                        stopped.outcome.end = end;
                    }
                    break stopped;
                }
            }
        },
        Err(stopped) => stopped,
    };
    stopped.outcome
}

/// 終えた実行: 結果と、渡していない出力と、ホスト。
#[derive(Debug)]
pub(crate) struct Stopped<H> {
    pub(crate) outcome: Outcome,
    pub(crate) outputs: Vec<Output>,
    pub(crate) host: H,
}

/// 互換層を作る前に `end` で終えた結果 (命令 0、ホストの今の時刻)。
fn early<H: Host>(mut host: H, end: End) -> Stopped<H> {
    let outcome = Outcome { end, steps: 0, time: host.now(), peak_guest_bytes: 0 };
    Stopped { outcome, outputs: Vec::new(), host }
}

/// 待っていた隠していない x87 の例外 (#MF) の例外の番号。Windows は一つの番号だけを選ぶ: 無効な演算
/// (SF も立っていればスタックの誤り)、0 での割り算、非正規化数の相手 (無効な演算と同じ番号)、上位桁あふれ、
/// 下位桁あふれ、不正確の順 (guest/mf*.c を Windows 実機で動かした終了コード)。
///
/// # 契約
/// - 後: 待つ例外のうち上の順で最初のものの STATUS_FLOAT_* (無効な演算で SF なら STATUS_FLOAT_STACK_CHECK、非正規化数の相手は STATUS_FLOAT_INVALID_OPERATION)。待つ例外が無ければ不正確と同じ @test(sake::guests x87::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
const fn float_status(pending: FloatPending) -> u32 {
    let unmasked = pending.unmasked;
    if unmasked.contains(Exceptions::INVALID) && pending.stack_fault {
        return STATUS_FLOAT_STACK_CHECK;
    }
    if unmasked.contains(Exceptions::INVALID) {
        return STATUS_FLOAT_INVALID_OPERATION;
    }
    if unmasked.contains(Exceptions::ZERO_DIVIDE) {
        return STATUS_FLOAT_DIVIDE_BY_ZERO;
    }
    if unmasked.contains(Exceptions::DENORMAL) {
        return STATUS_FLOAT_INVALID_OPERATION;
    }
    if unmasked.contains(Exceptions::OVERFLOW) {
        return STATUS_FLOAT_OVERFLOW;
    }
    if unmasked.contains(Exceptions::UNDERFLOW) {
        return STATUS_FLOAT_UNDERFLOW;
    }
    STATUS_FLOAT_INEXACT_RESULT
}

/// SSE の例外 (#XM) の番号: 隠していない例外が計算の前に見つかるもの (無効な演算・非正規化数の相手・0 での
/// 割り算) なら STATUS_FLOAT_MULTIPLE_TRAPS、計算の後で見つかるもの (上位桁あふれ・下位桁あふれ・不正確)
/// なら STATUS_FLOAT_MULTIPLE_FAULTS (guest/sse.c を Windows 実機で動かした例外の番号)。
///
/// # 契約
/// - 後: `unmasked` に無効な演算・非正規化数の相手・0 での割り算があれば STATUS_FLOAT_MULTIPLE_TRAPS、無ければ STATUS_FLOAT_MULTIPLE_FAULTS @test(sake::guests sse::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
const fn simd_status(unmasked: Exceptions) -> u32 {
    let before = Exceptions::INVALID.with(Exceptions::DENORMAL).with(Exceptions::ZERO_DIVIDE);
    if unmasked.bits() & before.bits() == 0 { STATUS_FLOAT_MULTIPLE_FAULTS } else { STATUS_FLOAT_MULTIPLE_TRAPS }
}

/// 実行器の停止を、ゲストの中の例外にする。`mxcsr` は停止した後の MXCSR。対応範囲に無いものは `Err`。
///
/// # 契約
/// - 拒む: 割り込みと長すぎる命令は `Unsupported`
/// - 後: 実行器の停止の Windows の例外 (0 除算、桁あふれ、不正な命令、特権命令、ブレークポイント、単一ステップ、x87 の例外、SSE の例外は `mxcsr` を載せて、#GP はアドレス 0xFFFFFFFF の読みのアクセス違反)。ブレークポイントのアドレスは命令の後から 1 を引いた所 (Windows の KiTrap03、guest/seh.golden の break) @test(sake::guests seh::the_default_host_matches_windows) @test(sake::guests sse::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
pub(crate) fn exception(eip: u32, trap: Trap, mxcsr: u32) -> Result<Exception, End> {
    let plain = |code| Ok(Exception { code, eip, detail: Detail::Plain });
    match trap {
        Trap::DivideError(sake_cpu::alu::DivideError::ByZero) => plain(STATUS_INTEGER_DIVIDE_BY_ZERO),
        Trap::DivideError(sake_cpu::alu::DivideError::Overflow) | Trap::Overflow => plain(STATUS_INTEGER_OVERFLOW),
        Trap::InvalidOpcode => plain(STATUS_ILLEGAL_INSTRUCTION),
        Trap::Privileged => plain(STATUS_PRIVILEGED_INSTRUCTION),
        Trap::Breakpoint => Ok(Exception { code: STATUS_BREAKPOINT, eip: eip.wrapping_sub(1), detail: Detail::Plain }),
        Trap::SingleStep => plain(STATUS_SINGLE_STEP),
        Trap::FloatError(pending) => plain(float_status(pending)),
        Trap::SimdError(unmasked) => Ok(Exception { code: simd_status(unmasked), eip, detail: Detail::Simd { mxcsr } }),
        Trap::Protection => Ok(Exception { code: STATUS_ACCESS_VIOLATION, eip, detail: Detail::Access(Violation { addr: u32::MAX, access: Touch::Read }) }),
        Trap::Interrupt(vector) => Err(End::Unsupported(Unsupported::Interrupt(vector))),
        Trap::TooLong => Err(End::Unsupported(Unsupported::Instruction { eip, bytes: Vec::new() })),
    }
}

impl<H: Host, X: Executor, L: Leaves> Runtime<H, X, L> {
    /// 実行ファイルを解析し、プロセスを作り、入口のスレッドを用意する。
    pub(crate) fn launch(leaves: L, host: H, executor: X, program: Program<'_>, options: Options, delivery: Delivery) -> Result<(Runtime<H, X, L>, Windows), Stopped<H>> {
        let image = match pe::parse(program.exe) {
            Ok(image) => Executable::Flat(Box::new(image)),
            Err(_) if let Some(image) = crate::win::win16::Program::read(program.exe) => Executable::Segmented(Box::new(image)),
            Err(_) if let Ok(image) = pe::parse::<u64>(program.exe) => Executable::Wide(Box::new(image)),
            Err(pe::PeError::Unsupported(feature)) => return Err(early(host, End::Unsupported(Unsupported::Image(feature)))),
            Err(error @ (pe::PeError::Truncated(_) | pe::PeError::Malformed(_))) => return Err(early(host, End::BadImage(error))),
        };
        let mut host = host;
        let mut executor = executor;
        let region = executor.begin();
        let instance = host.begin();
        let (mut kernel, keeper) = match Kernel::new(instance, options.limits) {
            Ok(made) => made,
            Err(error) => return Err(early(host, End::from(error))),
        };
        let backings = match Backings::new(&mut kernel, options.limits.backing_bytes()) {
            Ok(backings) => backings,
            Err(error) => return Err(early(host, End::from(error))),
        };
        let mut runtime = Runtime {
            kernel,
            keeper,
            instance,
            backings,
            region,
            host,
            executor,
            leaves,
            state: State::new(options.step_limit),
            outputs: Vec::new(),
            held: VecDeque::new(),
            delivery,
            images: Vec::new(),
            observed: observe::Observed::default(),
        };
        let open = runtime.enter(Frame::Phase(Phase::Start));
        let started = runtime.start(image, program, options);
        runtime.leave(open);
        match started {
            Ok(win) => Ok((runtime, win)),
            Err(end) => {
                runtime.note_bare_stop(&end);
                Err(runtime.abandon(end))
            }
        }
    }

    /// 実行を終える。終わり方に依らず、ホストの資源 (開いたファイル・音の流れ) を返し
    /// ([`Windows::release_hosts`])、ホストへ出している要求は取り消しを求め、渡していない出力は、
    /// 渡し方が [`Delivery::Host`] ならホストへ渡し、そうでなければ返す。
    pub(crate) fn stop(self, win: &mut Windows, end: End) -> Stopped<H> {
        self.stop_keeping(win, end).0
    }

    /// [`Runtime::stop`] と同じく終え、葉の DLL の状態も返す。
    fn stop_keeping(mut self, win: &mut Windows, end: End) -> (Stopped<H>, L) {
        let open = self.enter(Frame::Phase(Phase::Finish));
        let (mut env, mut loans) = self.lent_env();
        win.release_hosts(&mut loans, &mut env);
        self.leave(open);
        self.note_end(win, &end);
        if let Some(meter) = self.executor.meter() {
            win.name_images(meter);
        }
        self.parted(end)
    }

    /// 互換層を作る前に終える (ホストの資源はまだ渡していない)。
    fn abandon(self, end: End) -> Stopped<H> {
        self.parted(end).0
    }

    /// 出している要求に取消を求め、出力を渡して、終わりと葉の DLL の状態に分ける。
    fn parted(mut self, end: End) -> (Stopped<H>, L) {
        let now = self.host.now();
        for (io, entry) in &mut self.state.in_flight {
            if !entry.cancel {
                entry.cancel = true;
                self.host.cancel(*io, now);
            }
        }
        self.note_outputs();
        self.flush();
        let outcome = Outcome { end, steps: self.state.steps, time: self.kernel.now(), peak_guest_bytes: self.backings.peak_bytes() };
        (Stopped { outcome, outputs: self.held.into_iter().collect(), host: self.host }, self.leaves)
    }

    /// 区切り一つ分を実行して、外との通信を運ぶ。終われば終わり方。
    ///
    /// 区切りはいつも待たずに返させる。区切りの途中でゲストが外へつなぎ始めて止まれば、返事は `courier` が
    /// 運ぶまで来ないので、実行の側で眠ると止まったことになる。待つのはここで行う。
    fn carried<C: Courier<L>>(&mut self, win: &mut Windows, courier: &mut C) -> Result<Option<End>, End> {
        let (until, requests) = match self.pump(win, Slice { steps: CARRIED_SLICE, wait: Wait::Return })? {
            Next::Ended(end) => return Ok(Some(end)),
            Next::Paused(Pause::Budget | Pause::Backlog) => (None, None),
            Next::Paused(Pause::Idle { until, host }) => (until, Some(host)),
        };
        let bells = courier.carry(&mut self.leaves)?;
        let rung = !bells.is_empty();
        for bell in bells {
            self.kernel.signal(bell.process, bell.object, SignalOp::Set(1))?;
        }
        let Some(requests) = requests else { return Ok(None) };
        if !rung {
            if courier.awaiting(&mut self.leaves) {
                let nap = Instant::from_nanos(self.host.now().nanos().saturating_add(CARRIED_NAP));
                self.host.sleep_until(until.into_iter().fold(nap, Instant::min));
            } else {
                match (until, requests) {
                    (_, Requests::Unannounced) => self.host.await_ready(until),
                    (Some(until), Requests::Settled) => self.host.sleep_until(until),
                    (None, Requests::Settled) => return Ok(Some(End::Hung)),
                }
            }
        }
        Ok(None)
    }

    /// 互換層が出した出力を渡し先へ移す。
    fn flush(&mut self) {
        for output in &self.outputs {
            self.state.standing.note(output);
        }
        match self.delivery {
            Delivery::Host => {
                for output in self.outputs.drain(..) {
                    crate::host::deliver(&mut self.host, output);
                }
            }
            Delivery::Hold(_) => self.held.extend(self.outputs.drain(..)),
        }
    }

    /// 後から書く標準入力へ書くか、閉じる。
    ///
    /// # 契約
    /// - 拒む: 待つスレッドを起こせなければ `End`
    /// - 後: [`Feed::Bytes`] は読む端があれば書き、無ければ [`Written::Unread`] @test(a_session_reads_input_as_it_is_fed)
    /// - 変える: self, win
    /// - 失敗: 変えうる self, win — 書いた後で起こす途中で止まる
    pub(crate) fn stdin(&mut self, win: &mut Windows, feed: Feed<'_>) -> Result<Written, End> {
        let (mut env, _) = self.lent_env();
        match feed {
            Feed::Bytes(bytes) => win.feed_input(&mut env, bytes),
            Feed::Close => win.close_input(&mut env).map(|()| Written::All),
        }
    }

    /// 取り出されるのを待つ出力の先頭。
    pub(crate) fn take_output(&mut self) -> Option<Output> {
        self.held.pop_front()
    }

    /// 取り出されるのを待つ出力の数。
    pub(crate) fn held(&self) -> usize {
        self.held.len()
    }

    /// 入力を届く時刻の順に積む。
    pub(crate) fn queue_input(&mut self, at: Instant, event: InputEvent) {
        self.state.inputs.push_back((at, event));
    }

    /// 積んだ入力の数と、最後の入力の時刻。
    pub(crate) fn queued_inputs(&self) -> (usize, Option<Instant>) {
        (self.state.inputs.len(), self.state.inputs.back().map(|(at, _)| *at))
    }

    /// 実行した命令の数、仮想時刻、ホストへ出している要求の数。
    pub(crate) fn progress(&self) -> (u64, Instant, usize) {
        (self.state.steps, self.kernel.now(), self.state.in_flight.len())
    }

    /// 今の画面の木。
    pub(crate) fn scene(&mut self) -> sake_scene::Scene {
        self.leaves.split().1.scene()
    }

    /// 包んだホスト。
    pub(crate) const fn host(&self) -> &H {
        &self.host
    }

    /// 包んだホストを書き換えられる形で貸す。
    pub(crate) const fn host_mut(&mut self) -> &mut H {
        &mut self.host
    }

    /// kome・実体・ホスト・出す要求・出力を互換層へ貸す環境。
    fn env(&mut self) -> Env<'_> {
        Env::new(&mut self.kernel, &mut self.backings, &mut self.region, &mut self.host, &mut self.state.outgoing, &mut self.state.drawn, &mut self.outputs)
    }

    /// ゲストかホストの出来事を互換層に扱わせる前に、貸すもの ([`Runtime::lent_env`]) を用意し、ゲストへ見せた「列が空」の印を消す ([`gui::Gui::entered`])。
    pub(super) fn entered(&mut self, win: &Windows) -> Result<(Env<'_>, Loans<'_>), End> {
        let (mut env, mut loans) = self.lent_env();
        loans.gui().entered(win, &mut env)?;
        Ok((env, loans))
    }

    /// 互換層へ貸す環境と、葉の DLL の状態を貸すもの。ゲストの出来事を扱うなら [`Runtime::entered`] で借りる。
    pub(super) fn lent_env(&mut self) -> (Env<'_>, Loans<'_>) {
        (Env::new(&mut self.kernel, &mut self.backings, &mut self.region, &mut self.host, &mut self.state.outgoing, &mut self.state.drawn, &mut self.outputs), Loans::new(&mut self.leaves))
    }

    /// kome の時刻をホストの時刻まで進め、その時刻までの期限を全て処理し終える。
    ///
    /// kome は一度の advance で処理する期限の数に目安を持ち、残れば `more` を返す。その途中の状態
    /// (ある期限は処理し、より早い時刻の別の期限はまだ) で互換層を呼ぶと、サービスの呼び出し・I/O の完了・
    /// 入力が、どこで区切ったかによって過ぎた期限の前にも後にも入り、ゲストの結果が目安で変わる (レビュー
    /// ada52fb7 §1 P1: 期限を一件ずつ処理すると、過ぎた待ちの期限より先に SetEvent が入った)。そこで、
    /// 残りが無くなるまで同じ時刻で呼び直す。生じた Effect は kome の列に溜まり (席は待ちを作ったときに
    /// 取ってある)、呼び出し側が後で全て処理する。互換層が見る kome の状態には、処理し残した過ぎた期限が無い。
    ///
    /// # 契約
    /// - 拒む: kome の失敗なら `End`
    /// - 後: kome の時刻をホストの時刻まで進め、その時刻までの期限を全て処理した (kome の advance を more が偽になるまで呼んだ) @test(sake::deadlines deadlines::every_batch_size_times_out_the_wait_before_the_event_is_set) @test(sake::deadlines deadlines::splitting_deadlines_changes_no_outcome)
    /// - 変える: self.state.clock_steps, self.executor, self.host, self.kernel
    /// - 失敗: 変えうる self.state.clock_steps, self.executor, self.host, self.kernel — 時刻を読んだ後で進める途中で止まる (計測器は進めた枠を閉じる)
    fn advance(&mut self) -> Result<(), End> {
        self.state.clock_steps = self.state.steps;
        let now = self.host.now();
        loop {
            let open = self.enter(Frame::Kome(KomeOp::Advance));
            let advanced = self.keeper.advance(&mut self.kernel, now);
            self.leave(open);
            if !advanced?.more() {
                return Ok(());
            }
        }
    }

    /// 実行権を返した後の時刻の進め: 前に時計を読んでから [`CLOCK_STEPS`] 命令以上実行していれば
    /// [`Runtime::advance`] で時計を読んで進め、そうでなければ時刻をそのままにする。
    ///
    /// 時計を読むのはホストの呼び出し (V8 では JS と Wasm の行き来) で、API を一度呼ぶたびに読むと実ゲームの
    /// 実行の数 % を占めた (NScripter の体験版で 25 万回)。ゲストから見える時刻は、実行した命令の数で
    /// [`CLOCK_STEPS`] ごとに進む刻みになる (Windows の GetTickCount の刻みと同じく、時刻は戻らず、止まり続けない)。
    /// 眠る・待つ前 ([`Runtime::idle`]) と、返した後に回し始めるときは、いつも時計を読む。
    ///
    /// # 契約
    /// - 拒む: kome の失敗なら `End`
    /// - 後: 前に時計を読んでから CLOCK_STEPS 命令以上実行していれば、kome の時刻をホストの時刻まで進めて期限を全て処理した。他は何も変えない @test(sake::deadlines deadlines::splitting_deadlines_changes_no_outcome) @test(sake-bench tests::a_clean_table_keeps_every_contract)
    /// - 変える: self.state.clock_steps, self.executor, self.host, self.kernel
    /// - 失敗: 変えうる self.state.clock_steps, self.executor, self.host, self.kernel — 時刻を読んだ後で進める途中で止まる
    fn advance_when_due(&mut self) -> Result<(), End> {
        if self.state.steps.saturating_sub(self.state.clock_steps) < CLOCK_STEPS {
            return Ok(());
        }
        self.advance()
    }

    /// 時刻を進めてから互換層を作る。
    fn start(&mut self, image: Executable, program: Program<'_>, options: Options) -> Result<Windows, End> {
        self.advance()?;
        self.leaves.split().1.start(program.fonts, program.font_list, &options)?;
        let settings = (options, self.leaves.shelf());
        Windows::start(&mut self.env(), image, program, settings)
    }

    /// 終わるか、`slice` の命令を実行し終えるか、出力が溜まるか、(`slice.wait` が
    /// [`Wait::Return`] なら) 次の出来事を待つまで回す。
    ///
    /// 返るのは、[`run`] が次の判断へ戻る場所 (実行権を貸す直前) だけである。実行権の途中では
    /// 切らないので、どう区切っても、[`run`] と同じ順に同じ判断をする (スレッドの切り替えも同じ)。
    ///
    /// # 契約
    /// - 拒む: 互換層か kome の失敗なら `End`
    /// - 後: 出力を渡し、Effect と終端と入力を処理し、止める条件 (終わり、ホストの停止、命令の上限、出力の溜まり、命令の予算、待ち) まで実行権を貸して回す。画面の書き換えの時刻ごとに、DC を返していないウィンドウの描いた面もホストへ渡す @test(sake::keptdc keptdc::a_window_drawn_through_a_kept_dc_reaches_the_host)。実行権の途中では切らない
    /// - 変える: self, win
    /// - 失敗: 変えうる self, win — 回す途中で止まる
    /// - 順序: 毎周、出力を渡し、Effect、終端、入力の順に処理してから止める条件を見て、画面の書き換えの時刻が来ていれば描いた面を渡し、その後で実行権を貸す
    pub(crate) fn pump(&mut self, win: &mut Windows, slice: Slice) -> Result<Next, End> {
        let mut left = slice.steps;
        if core::mem::take(&mut self.state.returned_idle) {
            self.advance()?;
        }
        loop {
            self.output();
            self.note_progress(win, false);
            let open = self.enter(Frame::Phase(Phase::Effects));
            let drained = self.drain(win);
            self.leave(open);
            if let Some(end) = drained? {
                return Ok(Next::Ended(end));
            }
            let open = self.enter(Frame::Phase(Phase::Collect));
            let collected = self.collect(win);
            self.leave(open);
            collected?;
            for reached in win.renew_timers(&mut self.kernel)? {
                win.enter_thread(&self.kernel, reached.thread)?;
                let (mut env, mut loans) = self.entered(win)?;
                win.ring(&mut loans, &mut env, reached)?;
            }
            let open = self.enter(Frame::Phase(Phase::Inputs));
            let delivered = self.inputs(win);
            self.leave(open);
            delivered?;
            if self.kernel.pending_effects() > 0 {
                continue;
            }
            if self.host.halted() {
                return Ok(Next::Ended(End::Halted));
            }
            if self.state.steps >= self.state.step_limit {
                return Ok(Next::Ended(End::StepLimit));
            }
            let (mut env, mut loans) = self.lent_env();
            let refreshed = gui::refresh(loans.gui(), &mut env);
            self.output();
            if let Delivery::Hold(limit) = self.delivery
                && self.held.len() >= limit.get()
            {
                return Ok(Next::Paused(Pause::Backlog));
            }
            if left == 0 {
                return Ok(Next::Paused(Pause::Budget));
            }
            let open = self.enter(Frame::Kome(KomeOp::Grant));
            let granted = self.kernel.grant(WORKER);
            self.leave(open);
            match granted? {
                Some(permit) => left = left.saturating_sub(self.slice(win, permit)?),
                None => match self.idled(slice.wait, self.next_refresh(refreshed))? {
                    Idle::Advanced => {}
                    Idle::Until { at, host } => {
                        self.state.returned_idle = true;
                        return Ok(Next::Paused(Pause::Idle { until: at, host }));
                    }
                    Idle::Nothing => return Ok(Next::Ended(End::Hung)),
                },
            }
        }
    }

    /// 次に画面を書き換える時刻 ([`gui::next_refresh`])。
    fn next_refresh(&self, refreshed: gui::Refreshed) -> Option<Instant> {
        gui::next_refresh(self.leaves.gui(), refreshed)
    }

    /// ホストから届いた入力を届いた順に、次に接続から渡された入力のうち届く時刻の来たものを、
    /// 互換層へ渡す。
    fn inputs(&mut self, win: &Windows) -> Result<(), End> {
        // 互換層の時刻 (kome が期限を処理し終えた時刻) まで。ホストの時計がその後に進んでいても、その先の
        // 入力は次に時刻を進めてから渡す (渡す時刻と kome の時刻を揃える)。
        let now = self.kernel.now();
        while let Some(event) = self.host.input(now) {
            self.note_input(&event);
            let (mut env, mut loans) = self.lent_env();
            loans.gui().input(win, &mut env, event)?;
        }
        while let Some((_, event)) = self.state.inputs.pop_front_if(|(at, _)| *at <= now) {
            self.note_input(&event);
            let (mut env, mut loans) = self.lent_env();
            loans.gui().input(win, &mut env, event)?;
        }
        Ok(())
    }

    /// 命令を `steps` 個実行して `stop` で止まった実行権を返し、期限の来た時刻を進め、進んだ分を実行したスレッドの CPU の時間に付ける。
    ///
    /// # 契約
    /// - 前: `permit` はこのカーネルの実行権 @caller
    /// - 拒む: kome が拒めば `End`。実行インスタンスは一つだけなので拒否はランタイムの障害で、実行を止めるので実行権は取り戻さない
    /// - 後: スレッドの次の状態で、進んだ時刻は実行したスレッドの使った時間 @test(sake::guests image::the_default_host_matches_windows) @test(sake::guests procthr::the_default_host_matches_windows)
    /// - 変える: self, win
    /// - 失敗: 変えうる self, win — 返した後で時刻を進められずに止まる
    ///
    /// 篩型で絞らない: 命令の数はどの値でも (kome が使った量として数える)
    #[flux_rs::spec(fn(&mut Self, &mut Windows, RunPermit, Stop, u64) -> Result<ThreadFate, End>)]
    fn hand_in(&mut self, win: &mut Windows, permit: RunPermit, stop: Stop, steps: u64) -> Result<ThreadFate, End> {
        let thread = permit.thread();
        let open = self.enter(Frame::Kome(KomeOp::Relinquish));
        let fate = self.kernel.relinquish(permit, stop, Budget::new(steps));
        self.leave(open);
        let fate = fate.map_err(|refused| End::Broken(Broken::Kernel(refused.error())))?;
        let before = self.kernel.now();
        self.advance_when_due()?;
        let now = self.kernel.now();
        if now != before {
            win.charge(thread, now.nanos().saturating_sub(before.nanos()))?;
        }
        Ok(fate)
    }

    /// 実行権を借りて命令を実行し、止まった理由を処理する。実行した数を返す。
    #[flux_rs::spec(fn(&mut Self, &mut Windows, RunPermit) -> Result<u64, End>)]
    fn slice(&mut self, win: &mut Windows, permit: RunPermit) -> Result<u64, End> {
        let thread = permit.thread();
        win.enter_thread(&self.kernel, thread)?;
        if let Some((cpu, gate)) = win.segmented(thread) {
            return self.slice16(win, permit, cpu, gate);
        }
        if let Some(cpu) = win.task64(thread) {
            return self.slice64(win, permit, cpu);
        }
        let mut cpu = win.cpu(thread).ok_or(End::Broken(Broken::State("実行権を得たスレッドの状態が無い")))?;
        let budget = permit.budget().get().min(self.state.step_limit.saturating_sub(self.state.steps));
        // ゲストの PeekMessageA が読む「列が空」の印は、タイマーの期限を過ぎていれば実行の前に消す。
        let (mut env, mut loans) = self.lent_env();
        loans.gui().clock_reached(win, &mut env)?;
        win.show_clock(&mut self.env(), thread)?;
        let (ran, broken, fault) = self.execute(win, &permit, &mut cpu, budget);
        let ran = ran.map_err(|broken| End::Broken(Broken::Executor(broken)))?;
        if let Some(broken) = broken {
            return Err(End::Broken(Broken::Memory(broken)));
        }
        self.state.steps = self.state.steps.saturating_add(ran.steps);
        self.host.ran(self.state.drawn.with(ran.steps));
        win.set_cpu(thread, cpu)?;
        let stop = match ran.exit {
            // 貸した量を使い切った。手前で止めたのは実行の手数の上限 (Options::step_limit) で、
            // そのときは実行を譲ったとして返す (実行はこの後 StepLimit で終わる)。
            Exit::Budget if ran.steps >= permit.budget().get() => Stop::BudgetExhausted,
            Exit::Budget => Stop::Yielded,
            Exit::Fault(_) => Stop::Fault(fault.ok_or(End::Broken(Broken::State("メモリの失敗の理由が無い")))?),
            Exit::Gate(_) | Exit::Trap(_) | Exit::Unsupported(_) | Exit::TimeStamp | Exit::LoadSegment(_) => Stop::Trap,
        };
        match self.hand_in(win, permit, stop, ran.steps)? {
            ThreadFate::Ready | ThreadFate::Exited(_) => return Ok(ran.steps),
            ThreadFate::Servicing => {}
        }
        let steps = ran.steps;
        let service = self.enter(Frame::Phase(Phase::Service));
        // 入口の名前を引くのは計るときだけ (計らなければ枠に入らないので、名前は使わない)。
        let frame = match ran.exit {
            Exit::Gate(addr) if X::METERED => win.gate_frame(addr),
            Exit::Gate(_) => Frame::Gate(sake_meter::Gate::Unknown),
            Exit::Budget | Exit::Fault(_) | Exit::Trap(_) | Exit::Unsupported(_) | Exit::TimeStamp | Exit::LoadSegment(_) => Frame::Phase(Phase::Exception),
        };
        let open = self.enter(frame);
        let captured = match ran.exit {
            Exit::Gate(addr) if X::METERED => self.call_begin(win, &cpu, addr),
            Exit::Gate(_) | Exit::Budget | Exit::Fault(_) | Exit::Trap(_) | Exit::Unsupported(_) | Exit::TimeStamp | Exit::LoadSegment(_) => None,
        };
        let serviced = self.entered(win).and_then(|(mut env, mut loans)| match ran.exit {
            Exit::Budget => Err(End::Broken(Broken::State("使い切った実行がサービス中になった"))),
            Exit::Gate(addr) => win.gate(&mut loans, &mut env, thread, addr),
            Exit::Fault(memory_fault) => win.raise_fault(&mut env, thread, cpu.eip, memory_fault, fault),
            Exit::TimeStamp => win.time_stamp(&mut env, thread),
            Exit::LoadSegment(load) => Err(End::Unsupported(Unsupported::Segment { eip: cpu.eip, selector: load.selector() })),
            Exit::Trap(trap) => exception(cpu.eip, trap, cpu.sse.mxcsr()).and_then(|exception| win.raise(&mut env, thread, exception)),
            Exit::Unsupported(unsupported) => Err(End::Unsupported(Unsupported::instruction(unsupported.eip, &unsupported.bytes, unsupported.len))),
        });
        if let Some(captured) = captured {
            self.call_end(win, thread, captured);
        }
        if let Err(end) = &serviced {
            self.note_stop(win, thread, &cpu, end);
        }
        self.leave(open);
        self.leave(service);
        serviced.map(|()| steps)
    }

    /// 実行できるスレッドが無い。次の出来事の時刻まで時計を進める。終端の時刻の分からない要求があれば、
    /// 眠るならその終端か次の出来事の時刻まで待ち、返すならそれを伝えて返す。見せていない面があれば、次の画面の書き換えの
    /// 時刻 `refresh` も出来事の時刻に数える。`wait` が [`Wait::Return`]
    /// でその時刻がまだ来ていなければ、待たずに返す。
    ///
    /// # 契約
    /// - 拒む: kome の失敗なら `End`
    /// - 後: 次の出来事の時刻も終端の時刻の分からない要求も無ければ、(眠るなら) 止まったと、(返すなら) 時刻無しで返す。返す指定で、時刻がまだ来ていないか時刻の分からない要求があれば、その時刻と要求の有無を返す @test(unannounced_completions_give_the_same_run_without_idle_waits)。眠る指定で時刻の分からない要求があれば、その終端か次の出来事の時刻まで待って時刻を進める @test(unannounced_completions_give_the_same_run_without_idle_waits)。他はその時刻まで眠って時刻を進める
    /// - 変える: self.state.clock_steps, self.executor, self.host, self.kernel
    /// - 失敗: 変えうる self.state.clock_steps, self.executor, self.host, self.kernel — 眠った後で進める途中で止まる (計測器は進めた枠を閉じる)
    fn idle(&mut self, wait: Wait, refresh: Option<Instant>) -> Result<Idle, End> {
        let queued = self.state.inputs.front().map(|(at, _)| *at);
        let (ready, pending) = match self.host.next_ready() {
            Ready::Idle => (None, false),
            Ready::Pending => (None, true),
            Ready::At(at) => (Some(at), false),
        };
        let candidates = [self.kernel.next_deadline(), ready, self.host.next_input(), queued, refresh];
        let next = candidates.into_iter().flatten().min();
        match (wait, next, pending) {
            (Wait::Sleep, None, false) => Ok(Idle::Nothing),
            // 接続した側は、後から入力を渡せる。
            (Wait::Return, None, false) => Ok(Idle::Until { at: None, host: Requests::Settled }),
            (Wait::Return, Some(next), _) if next > self.host.now() => Ok(Idle::Until { at: Some(next), host: if pending { Requests::Unannounced } else { Requests::Settled } }),
            (Wait::Return, None, true) => Ok(Idle::Until { at: None, host: Requests::Unannounced }),
            (Wait::Sleep, until, true) => {
                self.host.await_ready(until);
                self.advance()?;
                Ok(Idle::Advanced)
            }
            (Wait::Sleep, Some(next), false) | (Wait::Return, Some(next), _) => {
                self.host.sleep_until(next);
                self.advance()?;
                Ok(Idle::Advanced)
            }
        }
    }

    /// プロセスが回収された。資源が残っていないことを確かめて、終わり方を返す。
    fn finish(&mut self, win: &Windows) -> Result<End, End> {
        // 解放の知らせを全て受け取ってから数える。
        while let Some(effect) = self.poll_effect() {
            match effect {
                Effect::BackingReclaimed { backing } => self.reclaimed(backing)?,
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
        if !clean || !self.backings.is_empty() || !self.state.outgoing.is_empty() || !self.state.in_flight.is_empty() || win.open_handles() != 0 {
            return Err(End::Broken(Broken::Leak));
        }
        let code = win.exit_code().ok_or(End::Broken(Broken::State("終了コードの無い回収")))?;
        Ok(End::Exited { code, exception: win.exception() })
    }
}
