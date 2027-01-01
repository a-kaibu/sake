//! 実行統括: kome の Effect、ホストの完了、実行器の停止を受け取り、次の操作を選ぶ。
//!
//! 一つの実行は、一つの `Kernel` と一つの Windows プロセスを持つ。実行器は一つの worker として
//! 実行権を借りて命令を実行し、止まった理由に応じて互換層を呼ぶ。実行できるスレッドが無ければ、
//! kome の期限とホストの完了のうち早い方まで時計を進める。

use sake_kernel32_core::counts::Tally;
use sake_kernel32_core::counts::Allowance;
use sake_kernel32_core::counts::Since;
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
use sake_run::{flight, sample, standing};
mod io;
mod metered;
mod observe;
mod segmented;
mod slice;
mod saved;
mod state;
mod wide;

pub use sake_core::exec::{Cached, Executor, Metered, Reference, WideExecutor};
pub use self::saved::{Unopened, Unsaved};
pub use self::slice::{Feed, Pause, Requests, Slice, Wait};
pub use sake_run::options::{Arguments, DEFAULT_NAME, ExeName, FontList, Library, MachineFont, Options, Outcome, Program, Speakers, Stdin, CodePage, Screen, OpenGl, PopupMenus, join_arguments};
use self::state::State;
mod fault;
pub(crate) use fault::{Stopped, exception};
use fault::early;
mod carried;
pub use carried::{Courier, run_program, run_carried};
use carried::{CARRIED_SLICE, CARRIED_NAP};
mod pump;
mod turn;
mod part;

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
    /// 保存に書く、機械のフォントの中身の SHA-256。
    font_digests: saved::FontDigests,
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

impl<H: Host, X: Executor, L: Leaves> Runtime<H, X, L> {
    /// 実行ファイルを解析し、プロセスを作り、入口のスレッドを用意する。
    pub(crate) fn launch(leaves: L, host: H, executor: X, program: Program<'_>, options: Options, delivery: Delivery) -> Result<(Runtime<H, X, L>, Windows), Stopped<H>> {
        let image = match pe::parse(program.exe) {
            Ok(image) => Executable::Flat(Box::new(image)),
            Err(_) if let Some(image) = sake_win16_core::program::Program::read(program.exe) => Executable::Segmented(Box::new(image)),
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
            font_digests: saved::FontDigests::default(),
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
}
