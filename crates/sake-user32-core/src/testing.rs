//! 試験で使う値の作り方。

use kome::{InstanceId, ProcessId, ThreadId};
use proptest::prelude::*;
use sake_gdi32_core::windowed::WindowSurfaces;
use sake_geom::{Point, Rect};
use sake_host::screen::Screen;
use sake_kernel32_core::codepage::CodePage;
use sake_ordered::BTreeMap;
use sake_text::Wide;
use sake_winapi::args::Hwnd;
use sake_winapi::guest::Guest;

use crate::menu::Menus;
use crate::menu::calls::Editing;
use crate::stray::{ComboLists, ImeNumbers, Strays};
use crate::window::{Family, Life, NewWindow};
use crate::windowmenu::WindowMenus;
use crate::windows::Windows;

/// 任意の辺の矩形。
pub(crate) fn any_rect() -> impl Strategy<Value = Rect<i32>> {
    (any::<i32>(), any::<i32>(), any::<i32>(), any::<i32>()).prop_map(|(left, top, right, bottom)| Rect { left, top, right, bottom })
}

/// 番号 `number` のスレッド。
pub(crate) fn thread_of(number: u32) -> ThreadId {
    ThreadId::saved(number, core::num::NonZeroU32::MIN, InstanceId::new(1))
}

/// 番号 1 と 2 のスレッドだけがある表。
pub(crate) fn numbered_thread(id: u32) -> Option<ThreadId> {
    (id == 1 || id == 2).then(|| thread_of(id))
}

/// 番号とスレッドの組の、最上位のウィンドウがある表。
pub(crate) fn windows_of(opened: &[(Hwnd, u32)]) -> Windows {
    windows_in(opened.iter().map(|&(hwnd, thread)| (hwnd, thread, Family::Top, Vec::new())))
}

/// ハンドル、スレッドの番号、家族の位置、子の組のウィンドウがある表。
pub(crate) fn windows_in(opened: impl IntoIterator<Item = (Hwnd, u32, Family, Vec<Hwnd>)>) -> Windows {
    windows_styled(opened.into_iter().map(|(hwnd, thread, family, children)| (hwnd, Styled { thread, family, children, style: 0, ex_style: 0, visible: false })))
}

/// 試験の表に開くウィンドウの、様式と家族。
pub(crate) struct Styled {
    pub(crate) thread: u32,
    pub(crate) family: Family,
    pub(crate) children: Vec<Hwnd>,
    pub(crate) style: u32,
    pub(crate) ex_style: u32,
    pub(crate) visible: bool,
}

/// 様式と家族を選んだ、画面の左上の小さいウィンドウがある表。
pub(crate) fn windows_styled(opened: impl IntoIterator<Item = (Hwnd, Styled)>) -> Windows {
    let mut windows = Windows::default();
    let mut surfaces = WindowSurfaces::new(Screen::Xga);
    let at = Rect { left: 0, top: 0, right: 1, bottom: 1 }.wrapped(Point { x: 0, y: 0 });
    for (hwnd, Styled { thread, family, children, style, ex_style, visible }) in opened {
        let new = NewWindow { atom: 0xC001, thread: thread_of(thread), proc_addr: 0, style, ex_style, instance: 0, window: at, client: at, visible, text: Wide::default(), life: Life::Alive, family, children };
        windows.open(&mut surfaces, hwnd, new);
    }
    windows
}

/// スレッド 1 の、画面の左上に大きさ `size` で見えているトップレベルのウィンドウ `hwnd` だけの表。
pub(crate) fn visible_window(hwnd: Hwnd, size: Point<i32>) -> Windows {
    visible_windows(&[hwnd], size)
}

/// スレッド 1 の、画面の左上に大きさ `size` で重なって見えているトップレベルのウィンドウの表。
pub(crate) fn visible_windows(opened: &[Hwnd], size: Point<i32>) -> Windows {
    let mut windows = Windows::default();
    let mut surfaces = WindowSurfaces::new(Screen::Xga);
    let at = Rect { left: 0, top: 0, right: size.x, bottom: size.y }.wrapped(Point { x: 0, y: 0 });
    for &hwnd in opened {
        let new = NewWindow { atom: 0xC001, thread: thread_of(1), proc_addr: 0, style: 0, ex_style: 0, instance: 0, window: at, client: at, visible: true, text: Wide::default(), life: Life::Alive, family: Family::Top, children: Vec::new() };
        windows.open(&mut surfaces, hwnd, new);
    }
    windows
}

/// 開く一覧も IME のウィンドウも無い状態。
struct Nothing;

impl ComboLists for Nothing {
    fn combo_list(&self, _: Hwnd) -> bool {
        false
    }
}

impl ImeNumbers for Nothing {
    fn ime_window(&self, _: Hwnd) -> bool {
        false
    }
}

/// 表に無いハンドルを持たない状態。
pub(crate) const fn no_strays() -> Strays<'static> {
    Strays { combo: &Nothing, ime: &Nothing }
}

/// `at` から 128 バイトを 0xAA にし、初めに `words` を置いたメモリ。
pub(crate) fn memory_at(at: u32, words: &[u32]) -> BTreeMap<u32, u8> {
    let mut memory: BTreeMap<u32, u8> = (at..at.wrapping_add(128)).map(|at| (at, 0xAA)).collect();
    for (byte, at) in words.iter().flat_map(|word| word.to_le_bytes()).zip(at..) {
        memory.insert(at, byte);
    }
    memory
}

/// `memory` を持つ一つ目のプロセスのメモリ。
pub(crate) fn guest_of(memory: &mut BTreeMap<u32, u8>) -> Guest<'_> {
    Guest::new(memory, ProcessId::saved(1, core::num::NonZeroU32::MIN, InstanceId::new(1)))
}

/// 表と行と 1252 の、項目を足し替える関数の状態。
pub(crate) fn editing<'a>(menus: &'a mut Menus, bars: &'a WindowMenus, memory: &'a mut BTreeMap<u32, u8>) -> Editing<'a> {
    Editing { menus, bars, guest: guest_of(memory), code_page: CodePage::Western }
}

/// 長方形 (左, 上, 幅, 高さ)。
pub(crate) const fn rect(left: i32, top: i32, width: i32, height: i32) -> Rect<i32> {
    Rect { left: 0, top: 0, right: width, bottom: height }.wrapped(Point { x: left, y: top })
}
