//! WindowFromDC (Windows 実機 guest/widewin.golden・classdc.golden)。

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

use sake_core::end::Case;
use sake_winapi::args::{Hdc, Hwnd};
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};

use crate::cases::User32Case;
use crate::window::DESKTOP;

/// DC の描く先。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DcAim {
    /// ウィンドウの DC。
    Window(Hwnd),
    /// メモリの DC と NULL。
    Nothing,
    /// GetDC の画面の DC。
    Screen,
    /// 表示の装置の DC と、DC でないハンドル。
    Other,
}

impl DcAim {
    /// WindowFromDC の答え。
    ///
    /// # 契約
    /// - 拒む: `Other` なら `None` (Windows で測っていない)
    /// - 後: ウィンドウの DC はそのウィンドウ、画面の DC はデスクトップのウィンドウ、描く先の無い DC は 0 @test(the_aim_decides_the_answer) @kani(user_drawn_window)
    const fn shown(self) -> Option<u32> {
        match self {
            DcAim::Window(hwnd) => Some(hwnd.0),
            DcAim::Nothing => Some(0),
            DcAim::Screen => Some(DESKTOP),
            DcAim::Other => None,
        }
    }
}

/// DLL が DC の描く先を調べる頼み。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Lookup {
    /// 調べる DC。
    pub dc: Hdc,
}

impl Ask for Lookup {
    type Reply = DcAim;
}

/// `WindowFromDC(dc)`。
///
/// # 契約
/// - 拒む: 表示の装置の DC (CreateDCA)、NULL の他の DC でないハンドルなら `End` (Windows で測っていない)
/// - 後: [`DcAim`] の通りの答え。最後のエラーは変えない @test(the_aim_decides_the_answer) @test(sake::guests widewin::the_default_host_matches_windows) @test(sake::guests classdc::the_default_host_matches_windows)
pub struct WindowFromDc;

impl Operation for WindowFromDc {
    type Args = (Hdc,);
    type State<'a> = ();
    type Ask = Lookup;
    type Next = ();

    fn start((): (), (dc,): Self::Args) -> Result<Step<Lookup, ()>, Halt> {
        Ok(Step::Ask(Lookup { dc }, ()))
    }

    fn resume((): (), (): (), aim: DcAim) -> Result<Step<Lookup, ()>, Halt> {
        aim.shown().map(|value| Step::Done(Answer::new(value))).ok_or(Halt::Refused(Case::from(User32Case::NotWindowDc)))
    }
}
