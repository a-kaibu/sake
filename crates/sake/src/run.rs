//! 実行統括: kome の Effect、ホストの完了、実行器の停止を受け取り、次の操作を選ぶ。
//!
//! 一つの実行は、一つの `Kernel` と一つの Windows プロセスを持つ。実行器は一つの worker として
//! 実行権を借りて命令を実行し、止まった理由に応じて互換層を呼ぶ。実行できるスレッドが無ければ、
//! kome の期限とホストの完了のうち早い方まで時計を進める。

use std::collections::{BTreeMap, VecDeque};
use std::num::NonZeroUsize;

use kome::{BackingId, Budget, Effect, Instant, InstanceId, IoId, Kernel, RunPermit, Stop, ThreadFate, Timekeeper, WorkerId};
use sake_cpu::exec::{Exit, Gate, MemFault};
use sake_cpu::f80::Exceptions;
use sake_cpu::fpu::FloatPending;
use sake_cpu::inst::Trap;

use crate::end::{Broken, Detail, End, Exception, Touch, Unsupported, Violation};
use crate::host::{Host, InputEvent, Output, Ready};
use crate::mem::{Backings, Reclaimed, UnknownBacking};
use crate::pe;
use crate::win::error::{
    STATUS_ACCESS_VIOLATION, STATUS_BREAKPOINT, STATUS_FLOAT_DIVIDE_BY_ZERO,
    STATUS_FLOAT_INEXACT_RESULT, STATUS_FLOAT_INVALID_OPERATION, STATUS_FLOAT_MULTIPLE_FAULTS, STATUS_FLOAT_MULTIPLE_TRAPS,
    STATUS_FLOAT_OVERFLOW, STATUS_FLOAT_STACK_CHECK, STATUS_FLOAT_UNDERFLOW, STATUS_ILLEGAL_INSTRUCTION, STATUS_INTEGER_DIVIDE_BY_ZERO, STATUS_INTEGER_OVERFLOW,
    STATUS_PRIVILEGED_INSTRUCTION, STATUS_SINGLE_STEP,
};
use crate::win::{Env, GATE_FIRST, GATE_LAST, Outgoing, Windows};
use sake_meter::{Frame, KomeOp, Phase};

mod executor;
mod flight;
mod io;
mod metered;
mod observe;
mod options;
mod sample;
mod slice;

pub use executor::{Executor, Metered, Reference};
pub use slice::{Pause, Requests, Slice, Wait};
pub use options::{Arguments, DEFAULT_NAME, ExeName, Library, MachineFont, Options, Outcome, Program, Speakers, CodePage};
use flight::InFlight;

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
const GATE: Gate = Gate { first: GATE_FIRST, last: GATE_LAST };
/// 実行権を返すたびには時計を読まず、この数の命令を実行するごとに読む ([`Runtime::advance_when_due`])。
/// 最適化の段の実行で 1 ミリ秒に満たない量 (遅い参照実行でも数ミリ秒で、Windows の GetTickCount の刻み
/// 15.6 ミリ秒より細かい)。
const CLOCK_STEPS: u64 = 1 << 16;

/// 一つの実行。ホスト `H` と実行器 `X` を持つ ([`run`] は借りたものを、
/// [`crate::session::Session`] は渡されたものを持つ)。
pub(crate) struct Runtime<H: Host, X: Executor> {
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
    outgoing: BTreeMap<IoId, Outgoing>,
    /// 互換層が出し、まだ渡し先へ移していない出力。
    outputs: Vec<Output>,
    /// 渡し方が [`Delivery::Hold`] のとき、取り出されるのを待つ出力。
    held: VecDeque<Output>,
    /// 接続から渡され、まだ互換層へ渡していない入力 (届く時刻の順)。
    inputs: VecDeque<(Instant, InputEvent)>,
    in_flight: BTreeMap<IoId, InFlight>,
    steps: u64,
    options: Options,
    delivery: Delivery,
    /// 次の出来事を待たずに返した ([`Wait::Return`])。次に回すとき、まず時計を進める
    /// ([`Wait::Sleep`] で待った後と同じ順にする)。
    returned_idle: bool,
    /// 最後に時計を読んで kome の時刻を進めたときの、実行した命令の数 ([`Runtime::advance_when_due`])。
    clock_steps: u64,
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

/// 実行ファイル `exe` を `host` の上で、終わるまで実行する。
///
/// # 契約
/// - 後: 参照の実行器で、終わるまで実行した結果 (終わり方・命令の数・時刻・ゲストの最大の量) @test(sake::headless the_default_host_matches_windows)
/// - 変える: host
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
#[flux_rs::spec(fn<H>(&mut H, &[u8], Options) -> Outcome)]
pub fn run<H: Host>(host: &mut H, exe: &[u8], options: Options) -> Outcome {
    run_with(host, &mut Reference, exe, options)
}

/// [`run`] と同じく実行し、import は同じ所の DLL (`program.libraries`) からも探す。
///
/// # 契約
/// - 後: 起動し、終わるまで区切らずに回し、終わり方に依らずホストの資源を返してから結果を返す @test(sake::headless the_default_host_matches_windows)
/// - 変える: executor, host
/// - 順序: 終えてからホストの資源を返し、出力を渡してから結果を返す @test(a_host_failure_and_a_hang_return_every_host_file)
pub fn run_program<H: Host, X: Executor>(host: &mut H, executor: &mut X, program: Program<'_>, options: Options) -> Outcome {
    let whole = Slice { steps: u64::MAX, wait: Wait::Sleep };
    let stopped = match Runtime::launch(host, executor, program, options, Delivery::Host) {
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

/// [`run`] と同じく実行し、命令は `executor` で実行する。
///
/// # 契約
/// - 後: `executor` で、終わるまで実行した結果 @test(sake::headless the_default_host_matches_windows)
/// - 変える: executor, host
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
#[flux_rs::spec(fn<H, X>(&mut H, &mut X, &[u8], Options) -> Outcome)]
pub fn run_with<H: Host, X: Executor>(host: &mut H, executor: &mut X, exe: &[u8], options: Options) -> Outcome {
    run_program(host, executor, Program::exe(exe), options)
}

/// 終えた実行: 結果と、渡していない出力と、ホスト。
#[derive(Debug)]
pub(crate) struct Stopped<H> {
    pub(crate) outcome: Outcome,
    pub(crate) outputs: Vec<Output>,
    pub(crate) host: H,
}

/// # 契約
/// - 後: 互換層を作る前に `end` で終えた結果 (命令 0、ホストの今の時刻)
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
#[flux_rs::spec(fn(FloatPending) -> u32)]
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
#[flux_rs::spec(fn(Exceptions) -> u32)]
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
#[flux_rs::spec(fn(u32, Trap, u32) -> Result<Exception, End>)]
fn exception(eip: u32, trap: Trap, mxcsr: u32) -> Result<Exception, End> {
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

impl<H: Host, X: Executor> Runtime<H, X> {
    /// 実行ファイルを解析し、プロセスを作り、入口のスレッドを用意する。
    ///
    /// # 契約
    /// - 拒む: 読めないか扱わないイメージ、kome を作れない、互換層を作れなければ、その終わりの結果 (ホストを返す)
    /// - 後: 実行器とホストの実行を始め、kome と互換層を作って、入口のスレッドを実行待ちにした実行統括と Windows
    /// - 失敗: 何も変えない
    pub(crate) fn launch(host: H, executor: X, program: Program<'_>, options: Options, delivery: Delivery) -> Result<(Runtime<H, X>, Windows), Stopped<H>> {
        let image = match pe::parse(program.exe) {
            Ok(image) => image,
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
            outgoing: BTreeMap::new(),
            outputs: Vec::new(),
            held: VecDeque::new(),
            inputs: VecDeque::new(),
            in_flight: BTreeMap::new(),
            steps: 0,
            options,
            delivery,
            returned_idle: false,
            clock_steps: 0,
            images: Vec::new(),
            observed: observe::Observed::default(),
        };
        let open = runtime.enter(Frame::Phase(Phase::Start));
        let started = runtime.start(image, program);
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
    /// ([`Windows::release_host`])、ホストへ出している要求は取り消しを求め、渡していない出力は、
    /// 渡し方が [`Delivery::Host`] ならホストへ渡し、そうでなければ返す。
    ///
    /// # 契約
    /// - 後: ホストの資源 (開いたファイル・音の流れ) を返し、出している要求の取消を求め、出力を渡してから結果を返す
    /// - 変える: win.core, win.winmm, win.dsound
    /// - 順序: ホストの資源を返してから取消を求め、出力を渡す
    pub(crate) fn stop(mut self, win: &mut Windows, end: End) -> Stopped<H> {
        let open = self.enter(Frame::Phase(Phase::Finish));
        win.release_host(&mut self.env());
        self.leave(open);
        self.note_end(win, &end);
        if let Some(meter) = self.executor.meter() {
            win.name_images(meter);
        }
        self.abandon(end)
    }

    /// 互換層を作る前に終える (ホストの資源はまだ渡していない)。
    ///
    /// # 契約
    /// - 後: まだ取消を求めていない要求の取消を一度ずつ求め、出力を渡し先へ移して結果を返す
    fn abandon(mut self, end: End) -> Stopped<H> {
        let now = self.host.now();
        for (io, entry) in &mut self.in_flight {
            if !entry.cancel {
                entry.cancel = true;
                self.host.cancel(*io, now);
            }
        }
        self.note_outputs();
        self.flush();
        let outcome = Outcome { end, steps: self.steps, time: self.kernel.now(), peak_guest_bytes: self.backings.peak_bytes() };
        Stopped { outcome, outputs: self.held.into_iter().collect(), host: self.host }
    }

    /// 互換層が出した出力を渡し先へ移す。
    ///
    /// # 契約
    /// - 後: 互換層が出した出力を、渡し方に従ってホストへ渡すか、取り出されるまで持つ
    /// - 変える: self.held, self.host, self.outputs
    fn flush(&mut self) {
        match self.delivery {
            Delivery::Host => {
                for output in self.outputs.drain(..) {
                    crate::host::deliver(&mut self.host, output);
                }
            }
            Delivery::Hold(_) => self.held.extend(self.outputs.drain(..)),
        }
    }

    /// 取り出されるのを待つ出力の先頭。
    ///
    /// # 契約
    /// - 拒む: 持っている出力が無ければ `None`
    /// - 後: 持っている出力の先頭を取り出す
    /// - 変える: self.held
    /// - 失敗: 何も変えない
    pub(crate) fn take_output(&mut self) -> Option<Output> {
        self.held.pop_front()
    }

    /// 取り出されるのを待つ出力の数。
    ///
    /// # 契約
    /// - 後: 取り出されるのを待つ出力の数
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(&Self) -> usize)]
    pub(crate) fn held(&self) -> usize {
        self.held.len()
    }

    /// 入力を届く時刻の順に積む。
    ///
    /// # 契約
    /// - 後: 入力を列の終わりへ積む (届く時刻の順は呼ぶ側が守る)
    /// - 変える: self.inputs
    pub(crate) fn queue_input(&mut self, at: Instant, event: InputEvent) {
        self.inputs.push_back((at, event));
    }

    /// 積んだ入力の数と、最後の入力の時刻。
    ///
    /// # 契約
    /// - 後: 積んだ入力の数と、最後の入力の時刻
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(&Self) -> (usize, Option<Instant>))]
    pub(crate) fn queued_inputs(&self) -> (usize, Option<Instant>) {
        (self.inputs.len(), self.inputs.back().map(|(at, _)| *at))
    }

    /// 実行した命令の数、仮想時刻、ホストへ出している要求の数。
    ///
    /// # 契約
    /// - 後: 実行した命令の数、仮想時刻、ホストへ出している要求の数
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(&Self) -> (u64, Instant, usize))]
    pub(crate) fn progress(&self) -> (u64, Instant, usize) {
        (self.steps, self.kernel.now(), self.in_flight.len())
    }

    /// # 契約
    /// - 後: 包んだホスト
    pub(crate) const fn host(&self) -> &H {
        &self.host
    }

    /// # 契約
    /// - 後: 包んだホストを書き換えられる形で貸す
    /// - 変える: self.host
    pub(crate) const fn host_mut(&mut self) -> &mut H {
        &mut self.host
    }

    /// # 契約
    /// - 後: kome・実体・ホスト・出す要求・出力を互換層へ貸す環境
    /// - 変える: self.backings, self.host, self.kernel, self.outgoing, self.outputs, self.region
    fn env(&mut self) -> Env<'_> {
        Env::new(&mut self.kernel, &mut self.backings, &mut self.region, &mut self.host, &mut self.outgoing, &mut self.outputs)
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
    /// - 変える: self.clock_steps, self.executor, self.host, self.kernel
    /// - 失敗: 変えうる self.clock_steps, self.executor, self.host, self.kernel — 時刻を読んだ後で進める途中で止まる (計測器は進めた枠を閉じる)
    fn advance(&mut self) -> Result<(), End> {
        self.clock_steps = self.steps;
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
    /// - 変える: self.clock_steps, self.executor, self.host, self.kernel
    /// - 失敗: 変えうる self.clock_steps, self.executor, self.host, self.kernel — 時刻を読んだ後で進める途中で止まる
    fn advance_when_due(&mut self) -> Result<(), End> {
        if self.steps.saturating_sub(self.clock_steps) < CLOCK_STEPS {
            return Ok(());
        }
        self.advance()
    }

    /// # 契約
    /// - 拒む: 互換層を作れなければ `End`
    /// - 後: 時刻を進めてから互換層を作る
    /// - 変える: self
    /// - 失敗: 変えうる self — 時刻を進めた後か、互換層を作る途中で止まる
    fn start(&mut self, image: pe::Image, program: Program<'_>) -> Result<Windows, End> {
        self.advance()?;
        let (speakers, code_page) = (self.options.speakers, self.options.code_page);
        Windows::start(&mut self.env(), image, program, speakers, code_page)
    }

    /// 終わるか、`slice` の命令を実行し終えるか、出力が溜まるか、(`slice.wait` が
    /// [`Wait::Return`] なら) 次の出来事を待つまで回す。
    ///
    /// 返るのは、[`run`] が次の判断へ戻る場所 (実行権を貸す直前) だけである。実行権の途中では
    /// 切らないので、どう区切っても、[`run`] と同じ順に同じ判断をする (スレッドの切り替えも同じ)。
    ///
    /// # 契約
    /// - 拒む: 互換層か kome の失敗なら `End`
    /// - 後: 出力を渡し、Effect と終端と入力を処理し、止める条件 (終わり、ホストの停止、命令の上限、出力の溜まり、命令の予算、待ち) まで実行権を貸して回す。実行権の途中では切らない
    /// - 変える: self, win
    /// - 失敗: 変えうる self, win — 回す途中で止まる
    /// - 順序: 毎周、出力を渡し、Effect、終端、入力の順に処理してから止める条件を見て、その後で実行権を貸す
    pub(crate) fn pump(&mut self, win: &mut Windows, slice: Slice) -> Result<Next, End> {
        let mut left = slice.steps;
        if core::mem::take(&mut self.returned_idle) {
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
            if self.steps >= self.options.step_limit {
                return Ok(Next::Ended(End::StepLimit));
            }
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
                None => match self.idled(slice.wait)? {
                    Idle::Advanced => {}
                    Idle::Until { at, host } => {
                        self.returned_idle = true;
                        return Ok(Next::Paused(Pause::Idle { until: at, host }));
                    }
                    Idle::Nothing => return Ok(Next::Ended(End::Hung)),
                },
            }
        }
    }

    /// kome が実体を回収した。内容の台帳に照らし、置いてあった内容を解放するか、置けなかった実体の
    /// 項目を消す (ゲストへ確保の失敗を返した後の、正当な回収)。
    ///
    /// # 契約
    /// - 拒む: 台帳に無い実体 (知らない実体か二度目の回収) なら内部の不変条件の違反 (何も変えない) @test(sake::ledger ledger::an_unplaced_backing_waits_for_its_reclaim)
    /// - 後: 台帳から実体の項目を消し、置いてあった内容を解放する @test(sake::vmfail vmfail::a_refused_allocation_reaches_the_guest)
    /// - 変える: self.backings
    /// - 失敗: 何も変えない @test(sake::ledger ledger::an_unplaced_backing_waits_for_its_reclaim)
    fn reclaimed(&mut self, backing: BackingId) -> Result<(), End> {
        match self.backings.remove(backing) {
            Ok(Reclaimed::Freed | Reclaimed::Unplaced) => Ok(()),
            Err(UnknownBacking) => Err(End::Broken(Broken::State("台帳に無い実体が回収された"))),
        }
    }

    /// kome の Effect を全て処理する。プロセスが回収されたら終わり方を返す。
    ///
    /// # 契約
    /// - 拒む: 互換層の失敗か、台帳に無い実体が回収されれば `End`
    /// - 後: kome の Effect を全て処理する。プロセスが回収されれば終わり方を返し、他は `None`
    /// - 変える: self, win
    /// - 失敗: 変えうる self, win — 処理の途中で止まる
    fn drain(&mut self, win: &mut Windows) -> Result<Option<End>, End> {
        while let Some(effect) = self.poll_effect() {
            match effect {
                // 実行器は実行権を返してから互換層を呼ぶので、中断を求められる実行は残っていない。
                Effect::Interrupt { .. } | Effect::ObjectReclaimed { .. } => {}
                Effect::WaitDone { thread, outcome } => win.wait_done(&mut self.env(), thread, outcome)?,
                Effect::ThreadExited { thread, code, process: _ } => win.thread_exited(&mut self.env(), thread, code)?,
                Effect::ProcessExited { code, process } => {
                    // kome が対応を外した (通知は無い) ので、そのプロセスの速い経路の表を捨てる。
                    self.backings.exited(process);
                    win.process_exited(&mut self.env(), code)?;
                }
                Effect::ProcessReclaimed { process: _ } => return self.finish(win).map(Some),
                Effect::BackingReclaimed { backing } => self.reclaimed(backing)?,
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

    /// ホストから届いた入力を届いた順に、次に接続から渡された入力のうち届く時刻の来たものを、
    /// 互換層へ渡す。
    ///
    /// # 契約
    /// - 拒む: 入力を扱えなければ `End`
    /// - 後: ホストから kome の時刻までに届いた入力を届いた順に、次に積んだ入力のうち届く時刻が kome の時刻を過ぎていないものを、互換層へ渡す
    /// - 変える: self, win
    /// - 失敗: 変えうる self, win — 渡す途中で止まる
    /// - 順序: ホストの入力を先に、積んだ入力を後に渡す
    fn inputs(&mut self, win: &mut Windows) -> Result<(), End> {
        // 互換層の時刻 (kome が期限を処理し終えた時刻) まで。ホストの時計がその後に進んでいても、その先の
        // 入力は次に時刻を進めてから渡す (渡す時刻と kome の時刻を揃える)。
        let now = self.kernel.now();
        while let Some(event) = self.host.input(now) {
            self.note_input(&event);
            crate::win::user32::input::inject(win, &mut self.env(), event)?;
        }
        while let Some((_, event)) = self.inputs.pop_front_if(|(at, _)| *at <= now) {
            self.note_input(&event);
            crate::win::user32::input::inject(win, &mut self.env(), event)?;
        }
        Ok(())
    }

    /// 実行権を借りて命令を実行し、止まった理由を処理する。実行した数を返す。
    ///
    /// # 契約
    /// - 拒む: 実行権を得たスレッドの状態が無い、実行器かメモリの障害、拒否された実行権なら `End`。扱わない命令と割り込みは `Unsupported`
    /// - 後: 実行権の予算 (命令の上限まで) だけ命令を実行し、CPU の状態を保存し、実行権を返して、サービス中なら入口・例外を互換層で処理する。実行した数を返す
    /// - 変える: self, win
    /// - 失敗: 変えうる self, win — 実行した後で処理の途中で止まる
    /// - 順序: 期限を過ぎた「列が空」の印を消してから実行し、CPU を保存してから実行権を返し、(CLOCK_STEPS 命令ごとに) 時刻を進めてから互換層で処理する
    ///
    /// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
    #[flux_rs::spec(fn(&mut Self, &mut Windows, RunPermit) -> Result<u64, End>)]
    fn slice(&mut self, win: &mut Windows, permit: RunPermit) -> Result<u64, End> {
        let thread = permit.thread();
        let mut cpu = win.cpu(thread).ok_or(End::Broken(Broken::State("実行権を得たスレッドの状態が無い")))?;
        let budget = permit.budget().get().min(self.options.step_limit.saturating_sub(self.steps));
        // ゲストの PeekMessageA が読む「列が空」の印は、タイマーの期限を過ぎていれば実行の前に消す。
        win.clock_reached(&mut self.env())?;
        let (ran, broken, fault) = self.execute(win, &permit, &mut cpu, budget);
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
            Exit::Gate(_) | Exit::Trap(_) | Exit::Unsupported(_) | Exit::TimeStamp => Stop::Trap,
        };
        // 実行インスタンスは一つだけなので、拒否はランタイムの障害である。実行を止めるので、
        // 拒否された実行権は取り戻さない。
        let open = self.enter(Frame::Kome(KomeOp::Relinquish));
        let fate = self.kernel.relinquish(permit, stop, Budget::new(ran.steps));
        self.leave(open);
        let fate = fate.map_err(|refused| End::Broken(Broken::Kernel(refused.error())))?;
        self.advance_when_due()?;
        match fate {
            ThreadFate::Ready | ThreadFate::Exited(_) => return Ok(ran.steps),
            ThreadFate::Servicing => {}
        }
        let steps = ran.steps;
        let service = self.enter(Frame::Phase(Phase::Service));
        // 入口の名前を引くのは計るときだけ (計らなければ枠に入らないので、名前は使わない)。
        let frame = match ran.exit {
            Exit::Gate(addr) if X::METERED => win.gate_frame(addr),
            Exit::Gate(_) => Frame::Gate(sake_meter::Gate::Unknown),
            Exit::Budget | Exit::Fault(_) | Exit::Trap(_) | Exit::Unsupported(_) | Exit::TimeStamp => Frame::Phase(Phase::Exception),
        };
        let open = self.enter(frame);
        let captured = match ran.exit {
            Exit::Gate(addr) if X::METERED => self.call_begin(win, &cpu, addr),
            Exit::Gate(_) | Exit::Budget | Exit::Fault(_) | Exit::Trap(_) | Exit::Unsupported(_) | Exit::TimeStamp => None,
        };
        let mut env = self.env();
        let serviced = match ran.exit {
            Exit::Budget => Err(End::Broken(Broken::State("使い切った実行がサービス中になった"))),
            Exit::Gate(addr) => win.gate(&mut env, thread, addr),
            Exit::Fault(MemFault { addr, access, cause: _ }) => win.raise(&mut env, thread, Exception { code: STATUS_ACCESS_VIOLATION, eip: cpu.eip, detail: Detail::Access(Violation { addr, access: crate::win::touch(access) }) }),
            Exit::TimeStamp => win.time_stamp(&mut env, thread),
            Exit::Trap(trap) => exception(cpu.eip, trap, cpu.sse.mxcsr()).and_then(|exception| win.raise(&mut env, thread, exception)),
            Exit::Unsupported(unsupported) => {
                let bytes = unsupported.bytes.get(..usize::from(unsupported.len)).unwrap_or(&unsupported.bytes).to_vec();
                Err(End::Unsupported(Unsupported::Instruction { eip: unsupported.eip, bytes }))
            }
        };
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
    /// 眠るならその終端か次の出来事の時刻まで待ち、返すならそれを伝えて返す。`wait` が [`Wait::Return`]
    /// でその時刻がまだ来ていなければ、待たずに返す。
    ///
    /// # 契約
    /// - 拒む: kome の失敗なら `End`
    /// - 後: 次の出来事の時刻も終端の時刻の分からない要求も無ければ、(眠るなら) 止まったと、(返すなら) 時刻無しで返す。返す指定で、時刻がまだ来ていないか時刻の分からない要求があれば、その時刻と要求の有無を返す @test(unannounced_completions_give_the_same_run_without_idle_waits)。眠る指定で時刻の分からない要求があれば、その終端か次の出来事の時刻まで待って時刻を進める @test(unannounced_completions_give_the_same_run_without_idle_waits)。他はその時刻まで眠って時刻を進める
    /// - 変える: self.clock_steps, self.executor, self.host, self.kernel
    /// - 失敗: 変えうる self.clock_steps, self.executor, self.host, self.kernel — 眠った後で進める途中で止まる (計測器は進めた枠を閉じる)
    fn idle(&mut self, wait: Wait) -> Result<Idle, End> {
        let queued = self.inputs.front().map(|(at, _)| *at);
        let (ready, pending) = match self.host.next_ready() {
            Ready::Idle => (None, false),
            Ready::Pending => (None, true),
            Ready::At(at) => (Some(at), false),
        };
        let candidates = [self.kernel.next_deadline(), ready, self.host.next_input(), queued];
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
    ///
    /// # 契約
    /// - 拒む: 回収の後の知らせ、資源の漏れ、終了コードの無い回収なら内部の不変条件の違反
    /// - 後: 残りの解放の知らせを受け取ってから、kome と実体と要求とハンドルが全て空であることを確かめ、終わり方を返す
    /// - 変える: self.backings, self.executor, self.kernel
    /// - 失敗: 変えうる self.backings, self.executor, self.kernel — 知らせを受け取った後で漏れが分かる (計測器は知らせの枠を閉じる)
    /// - 順序: 解放の知らせを全て受け取ってから数える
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
        if !clean || !self.backings.is_empty() || !self.outgoing.is_empty() || !self.in_flight.is_empty() || win.open_handles() != 0 {
            return Err(End::Broken(Broken::Leak));
        }
        let code = win.exit_code().ok_or(End::Broken(Broken::State("終了コードの無い回収")))?;
        Ok(End::Exited { code, exception: win.exception() })
    }
}
