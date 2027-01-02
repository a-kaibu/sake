//! GetWindowDC (Windows 実機 guest/windc.golden)。
//!
//! 枠を含むウィンドウの全体へ描く DC を返す。原点はウィンドウの左上で、ReleaseDC で返す。

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

use kome::ThreadId;
use sake_core::end::Case;
use sake_geom::Rect;
use sake_save::Save;
use sake_winapi::args::Hwnd;
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};

use crate::cases::User32Case;
use crate::styles::WS_CLIPCHILDREN;
use crate::window::{DESKTOP, Window};
use crate::windows::Windows;

/// 画面の DC を指すウィンドウか: NULL とデスクトップのウィンドウ (Windows 実機 guest/deskdc.golden)。
///
/// # 契約
/// - 後: `hwnd` が 0 か [`DESKTOP`] なら真 @test(only_null_and_the_desktop_are_the_screen) @kani(user_screen_window)
#[must_use]
pub const fn screen_window(hwnd: u32) -> bool {
    hwnd == 0 || hwnd == DESKTOP
}

/// 使い続ける DC を持つクラスのウィンドウの区別。
pub trait KeptDcs {
    /// `hwnd` のクラスが CS_OWNDC か CS_CLASSDC の一方を持つか。
    fn keeps_dc(&self, hwnd: Hwnd) -> bool;
}

/// GetWindowDC の状態。
pub struct Framing<'a> {
    /// ウィンドウ。
    pub windows: &'a Windows,
    /// クラスの区別。
    pub kept: &'a dyn KeptDcs,
    /// 呼んだスレッド。
    pub thread: ThreadId,
}

/// DLL への頼み。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Frame {
    /// 持ち主のスレッド `owner` が呼んだプロセスのものか確かめる。別のプロセスなら DLL が止める。
    SameProcess {
        /// ウィンドウの持ち主のスレッド。
        owner: ThreadId,
    },
    /// 枠の層を持たせて全体へ描く DC を作る。
    Whole {
        /// ウィンドウ。
        hwnd: Hwnd,
        /// ウィンドウの長方形 (画面の座標)。
        window: Rect<i32>,
    },
}

/// [`Frame`] の答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Framed {
    /// 同じプロセス。
    Checked,
    /// 作って覚えた DC。
    Dc(u32),
    /// 子のウィンドウで枠の層を持てない。
    Child,
}

impl Ask for Frame {
    type Reply = Framed;
}

/// 途中。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Next {
    /// プロセスの確かめの後、`hwnd` の残りを確かめる。
    Checking(Hwnd),
    /// DC の答えを待つ。
    Making,
}

fn refused(case: User32Case) -> Halt {
    Halt::Refused(Case::from(case))
}

impl Framing<'_> {
    fn window(&self, hwnd: Hwnd) -> Result<&Window, Halt> {
        self.windows.get(&hwnd).ok_or(refused(User32Case::MissingWindow))
    }

    /// 枠の DC を作れる形か確かめて頼む。
    fn whole(&self, hwnd: Hwnd) -> Result<Step<Frame, Next>, Halt> {
        let window = self.window(hwnd)?;
        if window.style & WS_CLIPCHILDREN != 0 {
            return Err(refused(User32Case::WindowDcClippingChildren));
        }
        if self.kept.keeps_dc(hwnd) {
            return Err(refused(User32Case::WindowDcOfKeptDc));
        }
        Ok(Step::Ask(Frame::Whole { hwnd, window: window.window }, Next::Making))
    }
}

/// `GetWindowDC(hwnd)`。
///
/// # 契約
/// - 拒む: NULL とデスクトップのウィンドウ、無いウィンドウ、別のプロセスのウィンドウ、子のウィンドウ、WS_CLIPCHILDREN のウィンドウ、CS_OWNDC か CS_CLASSDC のクラスのウィンドウ (どれも Windows で測っていない) なら `End`
/// - 後: 枠を含むウィンドウの全体へ描く DC を返す @test(only_a_plain_window_gets_a_frame_dc) @test(sake::guests windc::the_default_host_matches_windows)
pub struct GetWindowDc;

impl Operation for GetWindowDc {
    type Args = (Hwnd,);
    type State<'a> = Framing<'a>;
    type Ask = Frame;
    type Next = Next;

    fn start(view: Framing<'_>, (hwnd,): Self::Args) -> Result<Step<Frame, Next>, Halt> {
        if screen_window(hwnd.0) {
            return Err(refused(User32Case::WindowDcOfScreen));
        }
        let owner = view.window(hwnd)?.thread;
        if owner != view.thread {
            return Ok(Step::Ask(Frame::SameProcess { owner }, Next::Checking(hwnd)));
        }
        view.whole(hwnd)
    }

    fn resume(view: Framing<'_>, next: Next, reply: Framed) -> Result<Step<Frame, Next>, Halt> {
        match (next, reply) {
            (Next::Checking(hwnd), Framed::Checked) => view.whole(hwnd),
            (Next::Making, Framed::Dc(dc)) => Ok(Step::Done(Answer::new(dc))),
            (Next::Making, Framed::Child) => Err(refused(User32Case::WindowDcOfChild)),
            (Next::Checking(_), Framed::Dc(_) | Framed::Child) | (Next::Making, Framed::Checked) => {
                Err(Halt::Broken(sake_core::end::Broken::State("GetWindowDC の頼みの答えが合わない")))
            }
        }
    }
}

/// GetDC の DLL への頼み。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Draw {
    /// 画面の DC を作る。
    Screen,
    /// 持ち主のスレッド `owner` が呼んだプロセスのものか確かめる。別のプロセスなら DLL が止める。
    SameProcess {
        /// ウィンドウの持ち主のスレッド。
        owner: ThreadId,
    },
    /// ウィンドウのクライアントの全体へ描く DC (使い続けるクラスならその DC) を返す。
    Window {
        /// ウィンドウ。
        hwnd: Hwnd,
    },
}

/// [`Draw`] の答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Drawn {
    /// 同じプロセス。
    Checked,
    /// 渡す DC。
    Dc(u32),
}

impl Ask for Draw {
    type Reply = Drawn;
}

/// `GetDC(hwnd)`。
///
/// # 契約
/// - 拒む: 無いウィンドウ、別のプロセスのウィンドウ、別のスレッドの CS_OWNDC か CS_CLASSDC のウィンドウなら `End`
/// - 後: NULL とデスクトップのウィンドウは画面の DC、他は (別のスレッドのウィンドウでも、持ち主に何も送らずに) ウィンドウの DC を返す @test(a_window_dc_is_asked_for_the_window) @test(sake::guests screen::the_default_host_matches_windows) @test(sake::guests classdc::the_default_host_matches_windows) @test(sake::guests owndc::the_default_host_matches_windows)
pub struct GetDc;

impl Operation for GetDc {
    type Args = (Hwnd,);
    type State<'a> = Framing<'a>;
    type Ask = Draw;
    type Next = Next;

    fn start(view: Framing<'_>, (hwnd,): Self::Args) -> Result<Step<Draw, Next>, Halt> {
        if screen_window(hwnd.0) {
            return Ok(Step::Ask(Draw::Screen, Next::Making));
        }
        let owner = view.window(hwnd)?.thread;
        if owner != view.thread {
            return Ok(Step::Ask(Draw::SameProcess { owner }, Next::Checking(hwnd)));
        }
        Ok(Step::Ask(Draw::Window { hwnd }, Next::Making))
    }

    fn resume(view: Framing<'_>, next: Next, reply: Drawn) -> Result<Step<Draw, Next>, Halt> {
        match (next, reply) {
            (Next::Checking(hwnd), Drawn::Checked) => {
                if view.kept.keeps_dc(hwnd) {
                    return Err(refused(User32Case::OtherThreadsOwnDc));
                }
                Ok(Step::Ask(Draw::Window { hwnd }, Next::Making))
            }
            (Next::Making, Drawn::Dc(dc)) => Ok(Step::Done(Answer::new(dc))),
            (Next::Checking(_), Drawn::Dc(_)) | (Next::Making, Drawn::Checked) => Err(Halt::Broken(sake_core::end::Broken::State("GetDC の頼みの答えが合わない"))),
        }
    }
}
