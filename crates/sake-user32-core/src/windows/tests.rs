//! 子を連れて動くウィンドウと、ウィンドウに付いてくる gdi32 の面。

use proptest::prelude::*;
use sake_gdi32_core::surface::{Area, Region};
use sake_gdi32_core::windowed::{Pane, Reach, WindowSurfaces};
use sake_geom::{Point, Rect, Size};
use sake_host::screen::{Screen, Viewer};
use sake_text::Wide;
use sake_winapi::args::Hwnd;

use super::Windows;
use crate::testing::thread_of;
use crate::styles::WS_CLIPSIBLINGS;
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
    /// 領域を置くか外す。
    Shape(u32, Option<(i32, i32, i32, i32)>),
}

/// 一手の全ての形。
fn moves() -> impl Strategy<Value = Move> {
    let spot = || (-9..9i32, -9..9i32, 0..5i32, 0..5i32);
    prop_oneof![
        (0..4u32, proptest::option::of(0..4u32), spot(), any::<bool>()).prop_map(|(at, parent, spot, shown)| Move::Open(at, parent, spot, shown)),
        (0..4u32, spot()).prop_map(|(at, spot)| Move::Place(at, spot)),
        (0..4u32, any::<bool>()).prop_map(|(at, shown)| Move::Show(at, shown)),
        (0..4u32).prop_map(Move::Close),
        (0..4u32, proptest::option::of(spot())).prop_map(|(at, shape)| Move::Shape(at, shape)),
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
        Move::Shape(at, shape) => {
            windows.set_shape(named(at), shape.map(|(left, top, width, height)| part(left.into(), top.into(), width.into(), height.into())));
            windows.see_family(surfaces, named(at));
        }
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
                let shaped = windows.client_shape(hwnd);
                prop_assert_eq!(windows.visible_part(hwnd).is_some(), area.is_some() || shaped.is_some());
                let chain = core::iter::successors(Some(hwnd), |at| windows.parent_of(*at));
                prop_assert_eq!(shaped.is_some(), chain.into_iter().any(|at| windows.shape(at).is_some()));
                for inside in shaped.iter().flat_map(Region::areas) {
                    let point = Point { x: inside.left, y: inside.top };
                    let own_has = windows.shape(hwnd).is_none_or(|shape| {
                        let (own, client) = (window.map(|window| window.window), window.map(crate::window::Window::client));
                        let shift = own.zip(client).map(|(own, client)| (i64::from(client.left).saturating_sub(own.left.into()), i64::from(client.top).saturating_sub(own.top.into())));
                        shift.is_some_and(|(x, y)| shape.contains(Point { x: point.x.saturating_add(x), y: point.y.saturating_add(y) }))
                    });
                    prop_assert!(own_has);
                }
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

/// 左上からの (左, 上, 幅, 高さ) の一枚の領域。
fn part(left: i64, top: i64, width: i64, height: i64) -> Region {
    Region::rect(Area::at(Point { x: left, y: top }, Size { width, height }))
}

#[test]
fn a_shaped_window_covers_only_its_region() {
    let (mut windows, mut surfaces) = (Windows::default(), WindowSurfaces::new(Screen::default()));
    windows.open(&mut surfaces, named(0), window(rect(100, 100, 50, 40), true, Family::Top, Vec::new()));
    let points = [Point { x: 101, y: 101 }, Point { x: 110, y: 110 }, Point { x: 150, y: 101 }];
    let cases = [(None, [true, true, false]), (Some(part(10, 10, 20, 20)), [false, true, false]), (Some(part(0, 0, 500, 500)), [true, true, false])];
    for (shape, covered) in cases {
        windows.set_shape(named(0), shape);
        assert_eq!(points.map(|at| windows.covers(named(0), at)), covered);
    }
    windows.set_shape(named(1), Some(part(0, 0, 1, 1)));
    assert_eq!((windows.shape(named(1)), windows.covers(named(1), Point { x: 0, y: 0 })), (None, false));
}

#[test]
fn a_child_is_inside_every_region_above_it() {
    let (mut windows, mut surfaces) = (Windows::default(), WindowSurfaces::new(Screen::default()));
    windows.open(&mut surfaces, named(0), window(rect(100, 100, 50, 40), true, Family::Top, vec![named(1)]));
    windows.open(&mut surfaces, named(1), window(rect(110, 105, 20, 20), true, Family::Child { parent: named(0), id: 1 }, Vec::new()));
    assert_eq!(windows.client_shape(named(1)), None);
    windows.set_shape(named(0), Some(part(0, 0, 25, 15)));
    assert_eq!(windows.client_shape(named(1)), Some(part(-10, -5, 25, 15)));
    windows.set_shape(named(1), Some(part(0, 0, 8, 30)));
    assert_eq!(windows.client_shape(named(1)), Some(part(0, 0, 8, 10)));
    assert_eq!(windows.close(&mut surfaces, named(1)).map(|window| window.style), Some(0));
    assert_eq!(windows.shape(named(1)), None);
}

proptest! {
    /// 全く透けるウィンドウはどの点も当たらず、戻すと長方形の中が当たる。
    #[test]
    fn a_clear_window_covers_nothing(x in 0..200i32, y in 0..200i32) {
        let (mut windows, mut surfaces) = (Windows::default(), WindowSurfaces::new(Screen::default()));
        windows.open(&mut surfaces, named(0), window(rect(100, 100, 50, 40), true, Family::Top, Vec::new()));
        let at = Point { x, y };
        windows.set_clear(named(0), true);
        prop_assert!(!windows.covers(named(0), at));
        windows.set_clear(named(0), false);
        prop_assert_eq!(windows.covers(named(0), at), (100..150).contains(&x) && (100..140).contains(&y));
    }
}

proptest! {
    /// 隠した最上位のウィンドウは、子と持ち物も当たらず隠れ、戻すと当たる。
    #[test]
    fn a_cloaked_window_veils_its_children_and_owned(cloaked in 0..3u32, x in 0..50i32, y in 0..40i32) {
        let (mut windows, mut surfaces) = (Windows::default(), WindowSurfaces::new(Screen::default()));
        let area = || rect(100, 100, 50, 40);
        windows.open(&mut surfaces, named(0), window(area(), true, Family::Top, Vec::new()));
        windows.open(&mut surfaces, named(1), window(area(), true, Family::Child { parent: named(0), id: 0 }, Vec::new()));
        windows.open(&mut surfaces, named(2), window(area(), true, Family::Owned { owner: named(0) }, Vec::new()));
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

/// 点 `at` が `area` の中か。
fn holds(area: Rect<i32>, at: Point<i32>) -> bool {
    at.x >= area.left && at.x < area.right && at.y >= area.top && at.y < area.bottom
}

proptest! {
    /// 親の子を並びの順に置いて、子の覆われない点を、上の兄弟を一つずつ調べる数え方と比べる。
    #[test]
    fn a_clipping_child_keeps_out_of_higher_siblings(
        children in proptest::collection::vec(((-4..8i32, -4..8i32, 0..8i32, 0..8i32), any::<bool>(), any::<bool>()), 1..4),
        x in 0..10i32,
        y in 0..10i32,
    ) {
        let mut windows = Windows::default();
        let mut surfaces = WindowSurfaces::new(Screen::Xga);
        let parent = named(0);
        windows.open(&mut surfaces, parent, window(rect(0, 0, 10, 10), true, Family::Top, Vec::new()));
        for (index, ((left, top, width, height), visible, clips)) in (1..).zip(&children) {
            let family = Family::Child { parent, id: 1 };
            let new = NewWindow { style: if *clips { WS_CLIPSIBLINGS } else { 0 }, ..window(rect(*left, *top, *width, *height), *visible, family, Vec::new()) };
            windows.open(&mut surfaces, named(index), new);
            windows.get_mut(parent).expect("親").children.push(named(index));
        }
        let point = Point { x, y };
        for (above, (index, (_, _, clips))) in (1..).zip(&children).enumerate().map(|(count, child)| (children.iter().take(count), child)) {
            let hidden = *clips && above.into_iter().any(|((left, top, width, height), visible, _)| *visible && holds(rect(*left, *top, *width, *height), point));
            let whole = part(0, 0, 10, 10);
            let left = windows.exposed(named(index), whole, Point { x: 0, y: 0 });
            let inside = left.areas().iter().any(|area| (area.left..area.right).contains(&x.into()) && (area.top..area.bottom).contains(&y.into()));
            prop_assert_eq!(inside, !hidden);
            prop_assert!(windows.covered(named(index)) || !hidden);
        }
    }
}
