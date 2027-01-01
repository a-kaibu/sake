//! 意識の文脈を読み書きする関数の処理。
//!
//! プロセスの意識は manifest か、SetProcessDpiAwarenessContext と SetProcessDPIAware の最初の一回で決まる。スレッドは引き継ぐか、
//! 自分の文脈を持つ。ウィンドウの文脈は作ったときのスレッドのもの。プロセスの意識を決める前に作ったウィンドウは、決めた意識になる。
//! ウィンドウのハンドルは作った順に大きくなるので、切り替えた時の次のハンドルを覚えれば、作った時の文脈が分かる。

mod aware;
mod process;
mod shcore;
#[cfg(test)]
mod tests;

use kome::ThreadId;
use sake_core::end::Case;
use sake_num::{Absent, OrAbsent as _};
use sake_ordered::BTreeMap;
use sake_save::Save;
use sake_winapi::args::{Handle, Hwnd};
use sake_winapi::error::WinError;
use sake_winapi::step::{Answer, Halt};
use sake_winapi::word::{FALSE, TRUE};

pub use aware::{Aware, Call, DeclaredManifest, EnableScaling, SetAwareness, GetThread, GetWindow, IsAware, SetAware, SetProcess, SetThread};
pub use shcore::{Report, get_awareness, set_awareness};
pub use process::{Handles, enable_scaling, is_aware, set_aware, set_process, system_dpi_for_process};

use super::context::{Context, Level};
use super::metrics::SCREEN_DPI;
use super::prepared::OtherDpi;
use crate::send::Windows;

sake_core::cases! {
    /// DPI の関数の、扱わない使い方。
    DpiCase {
        ProcessContext = "SetProcessDpiAwarenessContext の、引き継ぎの印か 96 でない DPI を持つ値",
        UnwritableAwareness = "GetProcessDpiAwareness の書けない受け取り先",
    }
}

/// プロセスの意識。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Process {
    /// 引き継いでいるスレッドの文脈。
    pub thread: Context,
    /// 引き継いでいるスレッドの作るウィンドウの文脈。
    pub window: Context,
}

impl Process {
    /// 文脈 `context` をスレッドもウィンドウも持つ意識。
    #[must_use]
    pub const fn of(context: Context) -> Self {
        Self { thread: context, window: context }
    }
}

/// 関数で決めたプロセスの意識と、決めた時の次のウィンドウのハンドル。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
struct Chosen {
    /// 意識。
    process: Process,
    /// これより前のハンドルのウィンドウは、決める前に作った。
    before: u32,
}

/// スレッドの文脈の切り替え一回。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
struct Switch {
    /// このハンドルから後のウィンドウに効く。
    from: u32,
    /// スレッドの文脈 (引き継ぎなら `None`)。
    own: Option<Context>,
}

/// manifest の決めた意識。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
enum Declared {
    /// まだ読んでいない。
    #[default]
    Unread,
    /// 読んだ答え。
    Read(Option<Process>),
}

/// 意識の状態。
#[derive(Clone, Debug, Default, PartialEq, Eq, Save)]
pub struct Awareness {
    /// 関数で決めたプロセスの意識。
    chosen: Option<Chosen>,
    /// スレッドの文脈の切り替えの列。
    switches: BTreeMap<ThreadId, Vec<Switch>>,
    /// manifest の決めた意識。
    declared: Declared,
    /// 画面と違う DPI の寸法を聞く関数の準備。
    pub other: OtherDpi,
}

impl Awareness {
    /// manifest をまだ読んでいないか。
    #[must_use]
    pub const fn unread(&self) -> bool {
        matches!(self.declared, Declared::Unread)
    }

    /// manifest の決めた意識を覚える。
    pub const fn declare(&mut self, declared: Option<Process>) {
        self.declared = Declared::Read(declared);
    }
}

/// 関数の借りる状態。
pub struct View<'a> {
    /// 意識の状態。
    pub awareness: &'a mut Awareness,
    /// 呼んだスレッド。
    pub thread: ThreadId,
    /// 次に作るウィンドウのハンドル。
    pub next_window: u32,
    /// デスクトップのウィンドウ。
    pub desktop: Hwnd,
    /// ウィンドウの表。
    pub windows: &'a dyn Windows,
    /// 文字の入力のためのウィンドウの表。
    pub input_windows: &'a dyn Windows,
}

impl View<'_> {
    /// 決まっているプロセスの意識。
    const fn process(&self) -> Option<Process> {
        match (self.awareness.chosen, self.awareness.declared) {
            (Some(chosen), _) => Some(chosen.process),
            (None, Declared::Read(declared)) => declared,
            (None, Declared::Unread) => None,
        }
    }

    /// 引き継いでいるスレッドの文脈。
    const fn default_context(&self) -> Context {
        match self.process() {
            Some(process) => process.thread,
            None => Context::UNAWARE,
        }
    }

    /// 呼んだスレッドの自分の文脈。
    fn own(&self) -> Option<Context> {
        self.awareness.switches.get(&self.thread).and_then(|switches| switches.last()).and_then(|switch| switch.own)
    }

    /// 呼んだスレッドの文脈。
    fn current(&self) -> Context {
        self.own().absent(Absent::Omitted, self.default_context())
    }

    /// プロセスの意識の段。スレッドの切り替えは含まない。
    #[must_use]
    pub const fn process_level(&self) -> Level {
        match self.process() {
            Some(process) => process.thread.level(),
            None => Level::Unaware,
        }
    }

    /// 呼んだスレッドの意識の段。
    #[must_use]
    pub fn level(&self) -> Level {
        self.current().level()
    }

    /// ウィンドウ `hwnd` の文脈。無いウィンドウは `None`。
    fn window_context(&self, hwnd: Hwnd) -> Option<Context> {
        if hwnd == self.desktop {
            return Some(Context::PER_MONITOR);
        }
        let thread = self.windows.thread_of(hwnd).or_else(|| self.input_windows.thread_of(hwnd))?;
        if let Some(chosen) = self.awareness.chosen.filter(|chosen| hwnd.0 < chosen.before) {
            return Some(chosen.process.window);
        }
        let switches = self.awareness.switches.get(&thread).into_iter().flatten();
        let own = switches.rev().find(|switch| switch.from <= hwnd.0).and_then(|switch| switch.own);
        Some(match (own, self.process()) {
            (Some(context), _) => context,
            (None, Some(process)) => process.window,
            (None, None) => Context::UNAWARE,
        })
    }

    /// 呼んだスレッドの自分の文脈を `own` にする。
    fn switch(&mut self, own: Option<Context>) {
        let from = self.next_window;
        let switches = self.awareness.switches.entry(self.thread).or_default();
        if switches.last().is_some_and(|last| last.from == from) {
            switches.pop();
        }
        switches.push(Switch { from, own });
    }

    /// プロセスの意識を決める。
    const fn choose(&mut self, context: Context) {
        self.awareness.chosen = Some(Chosen { process: Process::of(context), before: self.next_window });
    }
}

/// 扱わない使い方。
const fn refused(case: Case) -> Halt {
    Halt::Refused(case)
}

/// 無効な引数の答え。
const fn invalid(value: u32) -> Answer {
    Answer::fail(WinError::INVALID_PARAMETER, value)
}

/// `GetThreadDpiAwarenessContext()`。
///
/// # Errors
///
/// 止まらない。
pub fn get_thread(view: View<'_>, (): ()) -> Result<Answer, Halt> {
    Ok(Answer::new(view.current().raw()))
}

/// `SetThreadDpiAwarenessContext(文脈)`。96 でない DPI の文脈は受けない。引き継ぎの印のある値は、引き継ぎに戻す。
///
/// # Errors
///
/// 止まらない。
pub fn set_thread(mut view: View<'_>, (raw,): (Handle,)) -> Result<Answer, Halt> {
    let Some(context) = Context::of(raw.0).filter(|context| matches!(context.dpi(), 0 | SCREEN_DPI)) else {
        return Ok(invalid(0));
    };
    let previous = match view.own() {
        Some(own) => own.raw(),
        None => view.default_context().inherited(),
    };
    view.switch((!context.is_inherited()).then_some(context));
    Ok(Answer::new(previous))
}

/// `GetWindowDpiAwarenessContext(ウィンドウ)`。
///
/// # Errors
///
/// 止まらない。
pub fn get_window(view: View<'_>, (hwnd,): (Hwnd,)) -> Result<Answer, Halt> {
    let Some(context) = view.window_context(hwnd) else {
        return Ok(Answer::fail(WinError::INVALID_WINDOW_HANDLE, 0));
    };
    Ok(Answer::new(context.raw()))
}

/// `GetAwarenessFromDpiAwarenessContext(文脈)`。無効な値は -1。
///
/// # Errors
///
/// 止まらない。
pub const fn awareness_of((): (), (raw,): (Handle,)) -> Result<Answer, Halt> {
    let Some(context) = Context::of(raw.0) else {
        return Ok(invalid(u32::MAX));
    };
    Ok(Answer::new(context.level().value()))
}

/// `GetDpiFromDpiAwarenessContext(文脈)`。
///
/// # Errors
///
/// 止まらない。
pub const fn dpi_of((): (), (raw,): (Handle,)) -> Result<Answer, Halt> {
    let Some(context) = Context::of(raw.0) else {
        return Ok(invalid(0));
    };
    Ok(Answer::new(context.dpi()))
}

/// `AreDpiAwarenessContextsEqual(文脈, 文脈)`。
///
/// # Errors
///
/// 止まらない。
pub fn equal((): (), (left, right): (Handle, Handle)) -> Result<Answer, Halt> {
    let (Some(left), Some(right)) = (Context::of(left.0), Context::of(right.0)) else {
        return Ok(invalid(FALSE));
    };
    Ok(Answer::new(u32::from(left.same(right))))
}

/// `IsValidDpiAwarenessContext(文脈)`。
///
/// # Errors
///
/// 止まらない。
pub const fn valid((): (), (raw,): (Handle,)) -> Result<Answer, Halt> {
    let Some(_) = Context::of(raw.0) else {
        return Ok(invalid(FALSE));
    };
    Ok(Answer::new(TRUE))
}
