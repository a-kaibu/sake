//! 製品 (masu など) から sake を動かす公開の接続: 起動・区切った実行・停止・状態の取得・入出力。
//!
//! 接続する側が触るのはこのモジュールの型と、ホストの境界 ([`crate::host`])・設定と結果
//! ([`crate::run::Options`]・[`crate::run::Outcome`])・終わり方 ([`crate::end::End`]) だけで、互換層の
//! 表 (ウィンドウ、ハンドル、スレッド) は見せない。
//!
//! - 終わった実行を進める呼び出しは書けない: [`Session::advance`] と [`Session::cancel`] は
//!   `Session` を受け取り、終われば [`Ended`] を返す。
//! - 入力は届く時刻つきで渡す。積める数に上限があり ([`Flow::inputs`])、超えると拒む (背圧)。
//! - 出力 (画面と音) は取り出されるまで持つ。上限 ([`Flow::outputs`]) まで溜まると、実行を
//!   進めずに [`Pause::Backlog`] で返す (背圧)。
//! - 実行は区切って進め ([`Slice`])、次の出来事を待つときは、待つか時刻を返すかを選べる ([`Wait`])。
//!   区切りは実行権の切れ目だけに置くので、どう区切っても [`crate::run::run_program`] と同じ実行になる。
//! - ホストは借りずに持つ (`H: 'static`)。止めずに手放した `Session` はホストごと落ちるので、
//!   ホストの資源 (開いたファイルなど) はホストと一緒に返る。借りたホストで手放すと、互換層が
//!   開いたファイルを閉じないまま、ホストだけが残る。借りて使うなら [`crate::run::run_program`]
//!   (必ず最後まで動かして返す) を使い、`Session` からは [`Ended::host`] でホストを受け取る。

use std::num::NonZeroUsize;

use kome::Instant;
use sake_save::Save;

use crate::end::End;
use crate::host::{Host, InputEvent, Output, Resume, Written};
use crate::win::leaf::Leaves;
use crate::run::{Delivery, Executor, MachineFont, Next, Options, Outcome, Pause, Runtime, Slice, Stopped};
pub use crate::run::{Feed, Unopened, Unsaved};
use crate::win::Windows;

/// 入出力の列の上限 (背圧)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Flow {
    /// 積める入力の数。
    pub inputs: NonZeroUsize,
    /// 取り出されるまで持つ出力の数。
    pub outputs: NonZeroUsize,
}

impl Default for Flow {
    fn default() -> Flow {
        Flow { inputs: NonZeroUsize::MIN.saturating_add(255), outputs: NonZeroUsize::MIN.saturating_add(63) }
    }
}

/// 入力を受け取れなかった理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused {
    /// 積んだ入力が [`Flow::inputs`] に達している。実行を進めてから渡し直す。
    Full,
    /// 前に渡した入力より早い時刻 (入力は届く時刻の順に渡す)。
    Backwards {
        /// 前に渡した入力の時刻。
        last: Instant,
    },
}

/// 実行の状態。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Status {
    /// 実行した命令の数。
    pub steps: u64,
    /// 仮想時刻。
    pub time: Instant,
    /// 積んだまま、まだゲストへ渡していない入力の数。
    pub inputs: usize,
    /// 取り出されるのを待つ出力の数。
    pub outputs: usize,
    /// ホストへ出している記憶域の要求の数。
    pub requests: usize,
}

/// 終わった実行: 結果、取り出されなかった出力、返すホスト。
#[derive(Debug)]
pub struct Ended<H> {
    /// 結果。
    pub outcome: Outcome,
    /// 取り出されなかった出力 (出た順)。
    pub outputs: Vec<Output>,
    /// ホスト。
    pub host: H,
}

impl<H> From<Stopped<H>> for Ended<H> {
    fn from(stopped: Stopped<H>) -> Ended<H> {
        Ended { outcome: stopped.outcome, outputs: stopped.outputs, host: stopped.host }
    }
}

/// 起動の結果。
#[derive(Debug)]
pub enum Started<H: Host + 'static, X: Executor, L: Leaves> {
    /// 動いている。
    Running(Session<H, X, L>),
    /// 起動の途中で終わった (壊れた実行ファイル、扱わない import など)。
    Ended(Ended<H>),
}

/// 区切った実行の結果。
#[derive(Debug)]
pub enum Advanced<H: Host + 'static, X: Executor, L: Leaves> {
    /// まだ終わっていない。
    Paused(Session<H, X, L>, Pause),
    /// 終わった。
    Ended(Ended<H>),
}

/// [`Session::stdin`] の結果。
#[derive(Debug)]
pub enum Fed<H: Host + 'static, X: Executor, L: Leaves> {
    /// 実行は続く。[`Written::Unread`] なら、ゲストは読む端を全て閉じたか、標準入力は後から書くものでない。
    Running(Session<H, X, L>, Written),
    /// 書いたことで起こす途中で終わった。
    Ended(Ended<H>),
}

/// 動いている一つの実行。
///
/// 進めると `Session` を手放すので、終わった実行を進める呼び出しはコンパイルで落ちる。
///
/// ```compile_fail
/// use sake_host_fake::{Behavior, FakeHost};
/// use sake::run::{Options, Reference};
/// use sake::run::{Slice, Wait};
/// use sake::session::{Flow, Session, Started};
///
/// let Started::Running(session) = Session::<_, _, sake_windows::All>::start(FakeHost::new(Behavior::default()), Reference, &[][..], Options::default(), Flow::default()) else { return };
/// let _ = session.advance(Slice { steps: 1, wait: Wait::Sleep });
/// let _ = session.advance(Slice { steps: 1, wait: Wait::Sleep });
/// ```
///
/// 借りたホストでは始められない (手放したときに、開いたファイルがホストに残る)。
///
/// ```compile_fail,E0597
/// use sake_host_fake::{Behavior, FakeHost};
/// use sake::run::{Options, Reference};
/// use sake::session::{Flow, Session};
///
/// let mut host = FakeHost::new(Behavior::default());
/// let _ = Session::<_, _, sake_windows::All>::start(&mut host, Reference, &[][..], Options::default(), Flow::default());
/// ```
pub struct Session<H: Host + 'static, X: Executor, L: Leaves> {
    /// 実行統括と互換層 (進めるたびに `Session` を動かすので、中身は箱に置く)。
    inner: Box<Inner<H, X, L>>,
    flow: Flow,
}

struct Inner<H: Host + 'static, X: Executor, L: Leaves> {
    runtime: Runtime<H, X, L>,
    win: Windows,
}

impl<H: Host + 'static, X: Executor, L: Leaves> core::fmt::Debug for Session<H, X, L> {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        formatter.debug_struct("Session").field("status", &self.status()).field("flow", &self.flow).finish_non_exhaustive()
    }
}

impl<H: Host + 'static, X: Executor, L: Leaves + Save> Session<H, X, L> {
    /// 今の実行の全体を保存する。どこで区切った所でも保存でき、実行はそのまま続けられる。
    ///
    /// # Errors
    ///
    /// 取り出していない出力があるなど、保存できない ([`Unsaved`])。
    ///
    /// # 契約
    /// - 拒む: 取り出していない出力があれば `Outputs` @test(sake::saves waiting_outputs_are_taken_first)
    /// - 後: [`Session::open`] が同じ実行の続きにするバイト列 @test(sake::saves a_program_goes_on_in_another_host)
    pub fn save(&mut self) -> Result<Vec<u8>, Unsaved> {
        self.inner.runtime.save(&self.inner.win)
    }
}

impl<H: Host + Resume + 'static, X: Executor, L: Leaves + Save + Default> Session<H, X, L> {
    /// [`Session::save`] の保存を、ホスト `host` で続ける。ホストの記憶域には、開いていたファイルが同じ道筋にあること。`fonts` は、保存した実行に
    /// 添えたものと同じ機械のフォント。
    ///
    /// # Errors
    ///
    /// 保存を開けない理由と、受け取ったホスト。
    ///
    /// # 契約
    /// - 拒む: 保存を読めないか、フォントかファイルが足りなければ、その理由とホスト @test(sake::saves a_missing_file_or_font_refuses_the_save)
    /// - 後: 保存したときの続きから始まる接続。続いている音と画面と HTML の部品が、初めの出力になる @test(sake::saves a_program_goes_on_in_another_host)
    pub fn open(host: H, executor: X, saved: &[u8], fonts: &[MachineFont<'_>], flow: Flow) -> Result<Session<H, X, L>, (Unopened, H)> {
        Runtime::open(host, executor, saved, fonts, Delivery::Hold(flow.outputs)).map(|(runtime, win)| Session { inner: Box::new(Inner { runtime, win }), flow })
    }
}

impl<H: Host + 'static, X: Executor, L: Leaves> Session<H, X, L> {
    /// プログラム `program` (実行ファイルと、並べる DLL・実行名・引数。[`crate::run::run_program`] と同じ)
    /// を `host` の上で起動する。命令は `executor` で実行する。
    ///
    /// # 契約
    /// - 後: 起動できれば動いている対話。起動で止まれば、その終わり方とホスト @test(the_headless_scenario_through_a_session_matches_windows) @test(a_program_with_dlls_through_a_session_matches_run_program)
    pub fn start<'p>(host: H, executor: X, program: impl Into<crate::run::Program<'p>>, options: Options, flow: Flow) -> Started<H, X, L>
    where
        L: Default,
    {
        match Runtime::launch(L::default(), host, executor, program.into(), options, Delivery::Hold(flow.outputs)) {
            Ok((runtime, win)) => Started::Running(Session { inner: Box::new(Inner { runtime, win }), flow }),
            Err(stopped) => Started::Ended(stopped.into()),
        }
    }

    /// 後から書く標準入力へ書くか、閉じる。待っている読みは起き、次の [`Session::advance`] で進む。書く量は
    /// [`Session::unread_stdin`] を見て抑える (書いた分は全て持つ)。
    ///
    /// # 契約
    /// - 後: 書いたバイトをゲストが書いた順に読む @test(a_session_reads_input_as_it_is_fed)
    /// - 順序: 終わったときは、止める処理をしてから終わり方を返す
    #[must_use]
    pub fn stdin(mut self, feed: Feed<'_>) -> Fed<H, X, L> {
        let Inner { runtime, win } = &mut *self.inner;
        match runtime.stdin(win, feed) {
            Ok(written) => Fed::Running(self, written),
            Err(end) => {
                let Inner { runtime, mut win } = *self.inner;
                Fed::Ended(runtime.stop(&mut win, end).into())
            }
        }
    }

    /// 後から書く標準入力で、ゲストがまだ読んでいないバイトの数。
    ///
    /// # 契約
    /// - 後: 置いてある長さ。後から書く標準入力でなければ 0 @test(a_session_reads_input_as_it_is_fed)
    #[must_use]
    pub fn unread_stdin(&self) -> usize {
        self.inner.win.input_unread()
    }

    /// `slice` の区切りまで実行を進める。
    ///
    /// # 契約
    /// - 後: `slice` の区切りまで進め、区切りで止まれば対話を返し、終われば止めて (出している要求を取り消して) その終わり方 @test(any_slicing_runs_the_same)
    /// - 順序: 終わったときは、止める処理 (取消と回収) をしてから終わり方を返す @test(a_step_limit_anywhere_returns_every_host_file)
    #[must_use]
    pub fn advance(mut self, slice: Slice) -> Advanced<H, X, L> {
        let Inner { runtime, win } = &mut *self.inner;
        match runtime.pump(win, slice) {
            Ok(Next::Paused(pause)) => Advanced::Paused(self, pause),
            Ok(Next::Ended(end)) | Err(end) => {
                let Inner { runtime, mut win } = *self.inner;
                Advanced::Ended(runtime.stop(&mut win, end).into())
            }
        }
    }

    /// 実行を止める ([`End::Cancelled`])。ホストへ出している要求には取消を求める。
    ///
    /// # 契約
    /// - 後: `End::Cancelled` で止め、ホストへ出している要求に取消を求め、その時点までの状態を返す @test(cancelling_ends_with_the_state_so_far)
    /// - 順序: 取消を求めてから回収する @test(cancelling_anywhere_returns_every_host_file)
    #[must_use]
    pub fn cancel(self) -> Ended<H> {
        let Session { inner, flow: _ } = self;
        let Inner { runtime, mut win } = *inner;
        runtime.stop(&mut win, End::Cancelled).into()
    }

    /// 入力を、届く時刻 `at` とともに渡す。`at` が過ぎていれば、次に実行を進めたときに渡す。
    ///
    /// # Errors
    ///
    /// 積んだ入力が上限に達しているか、前に渡した入力より早い時刻。
    ///
    /// # 契約
    /// - 拒む: 積んだ入力が上限に達していれば `Full`、前に渡した入力より早ければ `Backwards` で、どちらも何も変えない
    /// - 後: 入力を時刻 `at` とともに積む (過ぎた時刻なら次に進めたときに渡す) @test(session_inputs_match_host_inputs)
    /// - 変える: self.inner
    /// - 失敗: 何も変えない @test(inputs_are_refused_when_full_or_backwards)
    pub fn input(&mut self, at: Instant, event: InputEvent) -> Result<(), Refused> {
        let (queued, last) = self.inner.runtime.queued_inputs();
        if queued >= self.flow.inputs.get() {
            return Err(Refused::Full);
        }
        if let Some(last) = last
            && at < last
        {
            return Err(Refused::Backwards { last });
        }
        self.inner.runtime.queue_input(at, event);
        Ok(())
    }

    /// 出力を出た順に一つ取り出す。
    ///
    /// # 契約
    /// - 拒む: 出力が無ければ `None`
    /// - 後: 出力を出た順に一つ取り出す @test(the_headless_scenario_through_a_session_matches_windows)
    /// - 変える: self.inner
    pub fn output(&mut self) -> Option<Output> {
        self.inner.runtime.take_output()
    }

    /// 実行の状態。
    ///
    /// # 契約
    /// - 後: 実行した命令の数、仮想の時刻、積んだ入力と出力の数、出している要求の数 @test(a_full_backlog_holds_the_guest_until_drained)
    #[must_use]
    pub fn status(&self) -> Status {
        let (steps, time, requests) = self.inner.runtime.progress();
        let (inputs, _) = self.inner.runtime.queued_inputs();
        Status { steps, time, inputs, outputs: self.inner.runtime.held(), requests }
    }

    /// 今の画面の木: 見えるウィンドウと部品の役割・名前・状態・押す点。画面の絵を読まずに画面を知り、部品の点
    /// ([`sake_scene::Reach::At`]) を [`Session::input`] で押すのに使う。実行の結果は変えない (面の遅らせた塗りを済ませるだけ)。
    ///
    /// # 契約
    /// - 後: 今の状態の画面の木 @test(sake-cli::cli the_agent_reads_the_screen_and_presses_buttons)
    #[must_use]
    pub fn scene(&mut self) -> sake_scene::Scene {
        self.inner.runtime.scene()
    }

    /// ホスト (記憶域・時計・コンソール)。
    ///
    /// # 契約
    /// - 後: ホスト @test(the_headless_scenario_through_a_session_matches_windows)
    #[must_use]
    pub fn host(&self) -> &H {
        self.inner.runtime.host()
    }

    /// ホスト。[`Wait::Return`] で返った後に、仮想の時計を進めるときなどに使う。
    ///
    /// # 契約
    /// - 後: 書き換えられるホスト @test(the_headless_scenario_through_a_session_matches_windows)
    /// - 変える: self.inner
    pub fn host_mut(&mut self) -> &mut H {
        self.inner.runtime.host_mut()
    }
}
