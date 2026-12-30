//! 試験で使う値の作り方。

use kome::{InstanceId, ThreadId};
use sake_gdi32_core::windowed::WindowSurfaces;
use sake_geom::{Point, Rect};
use sake_host::screen::Screen;
use sake_text::Wide;
use sake_winapi::args::Hwnd;

use crate::window::{Family, Life, NewWindow};
use crate::windows::Windows;

/// 番号 `number` のスレッド。
pub(crate) fn thread_of(number: u32) -> ThreadId {
    ThreadId::saved(number, core::num::NonZeroU32::MIN, InstanceId::new(1))
}

/// 番号とスレッドの組の、最上位のウィンドウがある表。
pub(crate) fn windows_of(opened: &[(Hwnd, u32)]) -> Windows {
    windows_in(opened.iter().map(|&(hwnd, thread)| (hwnd, thread, Family::Top, Vec::new())))
}

/// ハンドル、スレッドの番号、家族の位置、子の組のウィンドウがある表。
pub(crate) fn windows_in(opened: impl IntoIterator<Item = (Hwnd, u32, Family, Vec<Hwnd>)>) -> Windows {
    let mut windows = Windows::default();
    let mut surfaces = WindowSurfaces::new(Screen::Xga);
    let at = Rect { left: 0, top: 0, right: 1, bottom: 1 }.wrapped(Point { x: 0, y: 0 });
    for (hwnd, thread, family, children) in opened {
        let new = NewWindow { atom: 0xC001, thread: thread_of(thread), proc_addr: 0, style: 0, ex_style: 0, instance: 0, window: at, client: at, visible: false, text: Wide::default(), life: Life::Alive, family, children };
        windows.open(&mut surfaces, hwnd, new);
    }
    windows
}
