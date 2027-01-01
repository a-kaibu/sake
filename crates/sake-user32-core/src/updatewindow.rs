//! UpdateWindow (Windows 実機 guest/bootdlg.golden・paintkids.golden・childshow.golden)。
//!
//! 更新の領域があれば WM_PAINT を直に送り、続けて子孫へも送って TRUE を返す。

#[cfg(test)]
mod tests;

use kome::ThreadId;
use sake_core::end::{Broken, Case};
use sake_winapi::args::Hwnd;
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};
use sake_winapi::word::TRUE;

use crate::cases::User32Case;
use crate::paints::Paints;
use crate::window::Family;
use crate::windows::Windows;

/// ウィンドウのクラスの区別。
pub trait GuestClasses {
    /// ゲストの登録したクラス (システムのクラスを受け継いだものも) のウィンドウか。
    fn guest_class(&self, hwnd: Hwnd) -> bool;
}

/// UpdateWindow の状態。
pub struct Updating<'a> {
    /// ウィンドウ。
    pub windows: &'a Windows,
    /// 描き直しの状態。
    pub paints: &'a mut Paints,
    /// クラスの区別。
    pub classes: &'a dyn GuestClasses,
    /// 呼んだスレッド。
    pub thread: ThreadId,
}

impl Updating<'_> {
    /// `hwnd` が画面に見えていて、更新の領域を持つか。
    fn needs_paint(&self, hwnd: Hwnd) -> bool {
        self.windows.shown(hwnd) && self.paints.get(hwnd).is_some_and(|paint| paint.update.pending())
    }
}

/// DLL が WM_PAINT を送る頼み。戻りは TRUE。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Flush {
    /// ウィンドウと子孫を親から順に描き直す。
    Tree(Vec<Hwnd>),
    /// 一つのウィンドウへ WM_PAINT を直に送る。
    One(Hwnd),
}

impl Ask for Flush {
    type Reply = ();
}

const fn broken(text: &'static str) -> Halt {
    Halt::Broken(Broken::State(text))
}

/// `UpdateWindow(hwnd)`。
///
/// # 契約
/// - 拒む: 呼んだスレッドのウィンドウでないか、親の更新の領域が子の下の他にもあるゲストのクラスの子なら `End`
/// - 後: ウィンドウも子孫も描くものが無ければ何も送らず TRUE。ウィンドウが見えていて更新の領域のあるゲストのクラスの子なら、親の更新の領域から子の下を除く。子孫があればウィンドウと子孫へ親から順に、無ければウィンドウへ WM_PAINT を頼む @test(only_a_window_with_an_update_is_painted) @test(sake::guests bootdlg::the_default_host_matches_windows) @test(sake::guests paintkids::the_default_host_matches_windows) @test(sake::guests childshow::the_default_host_matches_windows)
pub struct UpdateWindow;

impl Operation for UpdateWindow {
    type Args = (Hwnd,);
    type State<'a> = Updating<'a>;
    type Ask = Flush;
    type Next = ();

    fn start(view: Updating<'_>, (hwnd,): Self::Args) -> Result<Step<Flush, ()>, Halt> {
        view.windows.owned_by_thread(hwnd, view.thread).map_err(|case: User32Case| Halt::Refused(Case::from(case)))?;
        let children = view.windows.descendants(hwnd);
        let own = view.needs_paint(hwnd);
        if !own && !children.iter().any(|child| view.needs_paint(*child)) {
            return Ok(Step::Done(Answer::new(TRUE)));
        }
        let window = view.windows.get(&hwnd).ok_or(broken("ウィンドウが無い"))?;
        if own && let Family::Child { parent, .. } = window.family && view.classes.guest_class(hwnd) {
            let client = view.windows.get(&parent).ok_or(broken("子の親が無い"))?.client();
            let rect = window.window;
            if !view.paints.get_mut(parent).ok_or(broken("子の親が無い"))?.release(client, rect) {
                return Err(Halt::Refused(Case::from(User32Case::UpdateChildOverParent)));
            }
        }
        if children.is_empty() {
            return Ok(Step::Ask(Flush::One(hwnd), ()));
        }
        Ok(Step::Ask(Flush::Tree(core::iter::once(hwnd).chain(children).collect()), ()))
    }

    fn resume(_: Updating<'_>, (): (), (): ()) -> Result<Step<Flush, ()>, Halt> {
        Ok(Step::Done(Answer::new(TRUE)))
    }
}
