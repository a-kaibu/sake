use kome::ThreadId;
use proptest::prelude::*;
use sake_winapi::args::Hwnd;
use sake_winapi::error::WinError;
use sake_winapi::step::Answer;
use sake_winapi::word::{FALSE, TRUE};
use sake_gdi32_core::windowed::{Reach, WindowSurfaces};
use sake_host::screen::Screen;

use super::{ImeThreads, View, get_dlg_ctrl_id, get_dpi_for_window, get_parent, is_iconic, is_window, is_window_visible, is_zoomed};
use crate::styles::{WS_MAXIMIZE, WS_MINIMIZE};
use crate::testing::{no_strays, thread_of, windows_in};
use crate::window::Family;
use crate::windowmenu::WindowMenus;
use crate::windows::Windows;

struct NoIme;

impl ImeThreads for NoIme {
    fn ime_thread(&self, _: Hwnd) -> Option<ThreadId> {
        None
    }
    fn default_ime(&self, _: ThreadId) -> Option<Hwnd> {
        None
    }
}

const WINDOW: Hwnd = Hwnd(0x1001_0000);
const DESKTOP: Hwnd = Hwnd(0x0001_0010);

fn view<'a>(windows: &'a Windows, menus: &'a WindowMenus) -> View<'a> {
    View { windows, strays: no_strays(), ime: &NoIme, ime_parent: None, desktop: DESKTOP, thread: thread_of(1), menus }
}

fn styled(style: u32) -> Windows {
    let mut windows = windows_in([(WINDOW, 1, Family::Top, Vec::new())]);
    if let Some(window) = windows.get_mut(WINDOW) {
        window.style = style;
    }
    windows
}

proptest! {
    /// DPI を答えるのは在るウィンドウだけ。
    #[test]
    fn only_windows_have_a_dpi(hwnd in any::<u32>()) {
        let windows = styled(0);
        let expected = if hwnd == WINDOW.0 || hwnd == DESKTOP.0 { Answer::new(96) } else { Answer::fail(WinError::INVALID_PARAMETER, 0) };
        prop_assert!(get_dpi_for_window(view(&windows, &WindowMenus::default()), (Hwnd(hwnd),)) == Ok(expected));
    }

    /// ウィンドウとデスクトップだけがある。
    #[test]
    fn only_windows_and_the_desktop_exist(hwnd in any::<u32>()) {
        let windows = styled(0);
        let exists = hwnd == WINDOW.0 || hwnd == DESKTOP.0;
        prop_assert!(is_window(view(&windows, &WindowMenus::default()), (Hwnd(hwnd),)) == Ok(Answer::new(u32::from(exists))));
    }

    /// 見えるかは WS_VISIBLE による。
    #[test]
    fn visibility_follows_the_style(visible in any::<bool>()) {
        let mut windows = styled(0);
        let reach = if visible { Reach::Shown } else { Reach::Hidden };
        prop_assert!(windows.set_visible(&mut WindowSurfaces::new(Screen::Xga), WINDOW, reach).is_some());
        prop_assert!(is_window_visible(view(&windows, &WindowMenus::default()), (WINDOW,)) == Ok(Answer::new(u32::from(visible))));
    }

    /// 最大化と最小化は様式の旗。
    #[test]
    fn the_state_follows_the_style(style in any::<u32>()) {
        let windows = styled(style);
        let zoomed = if style & WS_MAXIMIZE != 0 { TRUE } else { FALSE };
        let iconic = if style & WS_MINIMIZE != 0 { TRUE } else { FALSE };
        prop_assert!(is_zoomed(view(&windows, &WindowMenus::default()), (WINDOW,)) == Ok(Answer::new(zoomed)));
        prop_assert!(is_iconic(view(&windows, &WindowMenus::default()), (WINDOW,)) == Ok(Answer::new(iconic)));
    }

    /// 子の親は子を持つウィンドウ。
    #[test]
    fn a_child_has_its_parent(id in any::<u32>()) {
        let parent = Hwnd(0x1001_0004);
        let windows = windows_in([(WINDOW, 1, Family::Child { parent, id }, Vec::new())]);
        prop_assert!(get_parent(view(&windows, &WindowMenus::default()), (WINDOW,)) == Ok(Answer::new(parent.0)));
    }
    /// 子は番号を、親の無いウィンドウは 0 を答える。
    #[test]
    fn a_child_has_its_id(id in any::<u32>()) {
        let child = windows_in([(WINDOW, 1, Family::Child { parent: Hwnd(0x1001_0004), id }, Vec::new())]);
        let menus = WindowMenus::default();
        prop_assert!(get_dlg_ctrl_id(view(&child, &menus), (WINDOW,)) == Ok(Answer::new(id)));
        prop_assert!(get_dlg_ctrl_id(view(&styled(0), &menus), (WINDOW,)) == Ok(Answer::new(0)));
    }
}
