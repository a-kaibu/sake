//! 隠したウィンドウの性質。

use proptest::prelude::*;
use sake_gdi32_core::windowed::WindowSurfaces;
use sake_geom::{Point, Rect};
use sake_host::screen::{Screen, Viewer};
use sake_winapi::args::Hwnd;

use crate::testing::thread_of;
use crate::window::{Family, Life, NewWindow};
use crate::windows::Windows;

/// ハンドル `at` 番目。
const fn named(at: u32) -> Hwnd {
    Hwnd(at.saturating_mul(2).saturating_add(2))
}

/// 長方形 (左, 上, 幅, 高さ)。
const fn rect(left: i32, top: i32, width: i32, height: i32) -> Rect<i32> {
    Rect { left: 0, top: 0, right: width, bottom: height }.wrapped(Point { x: left, y: top })
}

/// 長方形 `at` の、枠の無い見えるウィンドウ。
fn window(at: Rect<i32>, family: Family) -> NewWindow {
    NewWindow { atom: 0xC001, thread: thread_of(1), proc_addr: 0, style: 0, ex_style: 0, instance: 0, window: at, client: at, visible: true, text: sake_text::Wide::default(), life: Life::Alive, family, children: Vec::new() }
}

proptest! {
    /// 隠した最上位のウィンドウは、子と持ち物も当たらず隠れ、戻すと当たる。
    #[test]
    fn a_cloaked_window_veils_its_children_and_owned(cloaked in 0..3u32, x in 0..50i32, y in 0..40i32) {
        let (mut windows, mut surfaces) = (Windows::default(), WindowSurfaces::new(Screen::default()));
        let area = || rect(100, 100, 50, 40);
        windows.open(&mut surfaces, named(0), window(area(), Family::Top));
        windows.open(&mut surfaces, named(1), window(area(), Family::Child { parent: named(0), id: 0 }));
        windows.open(&mut surfaces, named(2), window(area(), Family::Owned { owner: named(0) }));
        windows.set_cloaked(named(cloaked), true);
        let at = Point { x: x.saturating_add(100), y: y.saturating_add(100) };
        for each in 0..3 {
            let veiled = cloaked == 0 || cloaked == each;
            prop_assert_eq!(windows.veiled(named(each)), veiled);
            prop_assert_eq!(windows.covers(named(each), at), !veiled);
        }
        let mut outputs = Vec::new();
        windows.show_veils(&mut surfaces, &mut Viewer { now: kome::Instant::ZERO, outputs: &mut outputs });
        prop_assert_eq!(surfaces.veil(named(0), windows.veiled(named(0))), false);
        prop_assert_eq!(surfaces.veil(named(2), windows.veiled(named(2))), false);
        windows.set_cloaked(named(cloaked), false);
        prop_assert!((0..3).all(|each| windows.covers(named(each), at)));
    }
}
