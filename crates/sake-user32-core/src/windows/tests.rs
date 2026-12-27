//! 子を連れて動くウィンドウと、ウィンドウに付いてくる gdi32 の面。

use proptest::prelude::*;
use sake_gdi32_core::windowed::{Pane, Reach, WindowSurfaces};
use sake_geom::{Point, Rect};
use sake_host::screen::Screen;
use sake_text::Wide;
use sake_winapi::args::Hwnd;

use super::Windows;
use crate::testing::thread_of;
use crate::window::{Family, Life, NewWindow};

/// 長方形 (左, 上, 幅, 高さ)。
const fn rect(left: i32, top: i32, width: i32, height: i32) -> Rect<i32> {
    Rect { left: 0, top: 0, right: width, bottom: height }.wrapped(Point { x: left, y: top })
}

/// 長方形 `at` の、枠の無いウィンドウ。
fn window(at: Rect<i32>, visible: bool, family: Family, children: Vec<Hwnd>) -> NewWindow {
    NewWindow { atom: 0xC001, thread: thread_of(1), proc_addr: 0, style: 0, ex_style: 0, instance: 0, window: at, client: at, visible, text: Wide::default(), life: Life::Alive, family, children }
}

/// ウィンドウの表の一手。番号は 0〜3 の組で、親は自分より小さい番号。
#[derive(Clone, Copy, Debug)]
enum Move {
    /// 作る (まだ無く、親が在るとき)。
    Open(u32, Option<u32>, (i32, i32, i32, i32), bool),
    /// 動かす。
    Place(u32, (i32, i32, i32, i32)),
    /// 見えるかを替える。
    Show(u32, bool),
    /// 壊す (子が無いとき)。
    Close(u32),
}

/// 一手の全ての形。
fn moves() -> impl Strategy<Value = Move> {
    let spot = || (-9..9i32, -9..9i32, 0..5i32, 0..5i32);
    prop_oneof![
        (0..4u32, proptest::option::of(0..4u32), spot(), any::<bool>()).prop_map(|(at, parent, spot, shown)| Move::Open(at, parent, spot, shown)),
        (0..4u32, spot()).prop_map(|(at, spot)| Move::Place(at, spot)),
        (0..4u32, any::<bool>()).prop_map(|(at, shown)| Move::Show(at, shown)),
        (0..4u32).prop_map(Move::Close),
    ]
}

/// 番号 `at` のハンドル。
const fn named(at: u32) -> Hwnd {
    Hwnd(at.saturating_mul(2).saturating_add(2))
}

/// `moves` を順に行う。
fn play(windows: &mut Windows, surfaces: &mut WindowSurfaces, step: Move) {
    let spread = |(left, top, width, height)| rect(left, top, width, height);
    match step {
        Move::Open(at, parent, spot, visible) => {
            let parent = parent.filter(|parent| *parent < at).map(named);
            if !windows.contains_key(&named(at)) && parent.is_none_or(|parent| windows.contains_key(&parent)) {
                let family = parent.map_or(Family::Top, |parent| Family::Child { parent, id: 1 });
                windows.open(surfaces, named(at), window(spread(spot), visible, family, Vec::new()));
                if let Some(parent) = parent.and_then(|parent| windows.get_mut(parent)) {
                    parent.children.push(named(at));
                }
            }
        }
        Move::Place(at, spot) => drop(windows.place(surfaces, named(at), spread(spot), spread(spot))),
        Move::Show(at, visible) => drop(windows.set_visible(surfaces, named(at), if visible { Reach::Shown } else { Reach::Hidden })),
        Move::Close(at) => {
            if windows.get(&named(at)).is_some_and(|window| window.children.is_empty()) {
                if let Some(parent) = windows.parent_of(named(at)).and_then(|parent| windows.get_mut(parent)) {
                    parent.children.retain(|child| *child != named(at));
                }
                drop(windows.close(surfaces, named(at)));
            }
        }
    }
}

proptest! {
    /// 作る・動かす・見せる・隠す・壊すをどの順にしても、gdi32 の面はウィンドウと同じ所にあり、自分と親の全てが見えるときだけ描ける。
    #[test]
    fn the_surfaces_follow_the_windows(moves in proptest::collection::vec(moves(), 0..24)) {
        let mut windows = Windows::default();
        let mut surfaces = WindowSurfaces::new(Screen::Xga);
        for step in moves {
            play(&mut windows, &mut surfaces, step);
            for hwnd in (0..4).map(named) {
                let window = windows.get(&hwnd);
                prop_assert_eq!(surfaces.origin(Pane::Client(hwnd)), window.map(|window| (window.client().left, window.client().top)));
                let size = window.filter(|_| windows.shown(hwnd)).map(|window| window.client().size()).filter(|(width, height)| *width > 0 && *height > 0);
                let layout = surfaces.layout(Pane::Client(hwnd));
                prop_assert_eq!((layout.width(), layout.height()), size.unwrap_or((0, 0)));
                let area = windows.child_area(hwnd);
                prop_assert_eq!(area.is_some(), windows.parent_of(hwnd).is_some());
                prop_assert!(area.is_none_or(|area| windows.shown(hwnd) || area.is_empty()));
                prop_assert_eq!(windows.visible_part(hwnd).is_some(), area.is_some());
            }
        }
    }

    /// 見えるのは自分と全ての先祖が見えるときで、見える子孫は子孫のうち見える道で届くもの。
    #[test]
    fn a_window_is_shown_when_every_ancestor_is(moves in proptest::collection::vec(moves(), 0..24)) {
        let mut windows = Windows::default();
        let mut surfaces = WindowSurfaces::new(Screen::Xga);
        for step in moves {
            play(&mut windows, &mut surfaces, step);
        }
        for hwnd in (0..4).map(named) {
            let chain: Vec<Hwnd> = core::iter::successors(Some(hwnd), |at| windows.parent_of(*at)).collect();
            prop_assert_eq!(windows.shown(hwnd), chain.iter().all(|at| windows.get(at).is_some_and(crate::window::Window::visible)));
            let below = windows.descendants(hwnd);
            for other in (0..4).map(named) {
                let under = core::iter::successors(windows.parent_of(other), |at| windows.parent_of(*at)).any(|at| at == hwnd);
                prop_assert_eq!(below.contains(&other), windows.contains_key(&hwnd) && under);
            }
            let seen = windows.visible_descendants(hwnd);
            for child in &below {
                let path = core::iter::successors(Some(*child), |at| windows.parent_of(*at)).take_while(|at| *at != hwnd);
                prop_assert_eq!(seen.contains(child), path.into_iter().all(|at| windows.get(&at).is_some_and(crate::window::Window::visible)));
            }
            let over = windows.overdrawn(hwnd);
            for other in (0..4).map(named) {
                let open = |at: &Hwnd| windows.get(at).is_some_and(|window| window.visible() && window.style & crate::styles::WS_CLIPCHILDREN == 0);
                let through = core::iter::successors(windows.parent_of(other), |at| windows.parent_of(*at)).take_while(|at| *at != hwnd).all(|at| open(&at));
                let drawn = below.contains(&other) && windows.get(&other).is_some_and(crate::window::Window::visible) && open(&hwnd) && through;
                prop_assert_eq!(over.contains(&other), drawn);
            }
        }
    }
}

/// 動かしたウィンドウの孫まで同じだけ動き、クライアントの大きさだけを替えれば動かない。座標があふれるなら何も変えない。
#[test]
fn placing_a_window_carries_its_children() {
    let mut windows = Windows::default();
    let mut surfaces = WindowSurfaces::new(Screen::Xga);
    windows.open(&mut surfaces, Hwnd(2), window(rect(10, 20, 100, 50), false, Family::Top, vec![Hwnd(4)]));
    windows.open(&mut surfaces, Hwnd(4), window(rect(15, 30, 40, 20), false, Family::Child { parent: Hwnd(2), id: 1 }, vec![Hwnd(6)]));
    windows.open(&mut surfaces, Hwnd(6), window(rect(16, 31, 5, 5), false, Family::Child { parent: Hwnd(4), id: 2 }, Vec::new()));
    let places = |windows: &Windows| [2, 4, 6].map(|hwnd| windows.get(&Hwnd(hwnd)).map(|window| (window.window, window.client())));
    assert_eq!(windows.place(&mut surfaces, Hwnd(2), rect(7, 24, 90, 60), rect(8, 25, 80, 50)), Some(()));
    let moved = [(rect(7, 24, 90, 60), rect(8, 25, 80, 50)), (rect(13, 35, 40, 20), rect(13, 35, 40, 20)), (rect(14, 36, 5, 5), rect(14, 36, 5, 5))].map(Some);
    assert_eq!(places(&windows), moved);
    let far = Rect { left: i32::MAX, top: 25, right: i32::MAX, bottom: 30 };
    assert_eq!(windows.place(&mut surfaces, Hwnd(2), far, far), None);
    assert_eq!(places(&windows), moved);
}

proptest! {
    #[test]
    fn a_parent_dc_child_borrows_its_parent(moves in proptest::collection::vec(moves(), 0..24)) {
        let mut windows = Windows::default();
        let mut surfaces = WindowSurfaces::new(Screen::Xga);
        for step in moves {
            play(&mut windows, &mut surfaces, step);
        }
        for hwnd in (0..4).map(named) {
            let child = windows.parent_of(hwnd);
            let clips = windows.get(&hwnd).is_some_and(|window| window.style & (crate::styles::WS_CLIPSIBLINGS | crate::styles::WS_CLIPCHILDREN) != 0);
            prop_assert_eq!(windows.lender(hwnd), child.filter(|_| !clips));
            prop_assert_eq!(windows.lent_part(hwnd).is_some(), child.is_some());
            if let (Some(part), false) = (windows.lent_part(hwnd), windows.shown(hwnd)) {
                prop_assert!(part.is_empty());
            }
            let whole = windows.child_area(hwnd).map(sake_gdi32_core::surface::Region::rect);
            for parent_dc in [false, true] {
                let reach = windows.dc_reach(hwnd, parent_dc, whole.clone());
                let lender = windows.lender(hwnd).filter(|_| parent_dc);
                prop_assert_eq!(reach.lender, lender);
                prop_assert_eq!(&reach.seen, &if lender.is_some() { windows.lent_part(hwnd) } else { windows.visible_part(hwnd) });
                prop_assert_eq!(&reach.system, &if lender.is_some() { None } else { whole.clone() });
            }
        }
    }
}
