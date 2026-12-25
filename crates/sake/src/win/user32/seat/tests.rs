//! 子を連れて動くウィンドウと、ウィンドウに付いてくる gdi32 の面と、Z 順の前後。

use proptest::prelude::{Strategy, any, prop_assert_eq, prop_oneof, proptest};

use super::Seat;
use crate::win::gdi32::windowed::{Reach, WindowSurfaces};
use crate::win::user32::control::{Control, Kind};
use crate::win::user32::frame::WS_EX_TOPMOST;
use crate::win::user32::input::mouse_target;
use crate::win::user32::stacking::Lift;
use crate::win::user32::{Family, Hwnd, Life, Point, Rect, Role, User, Window};

/// 長方形 (左, 上, 幅, 高さ)。
pub(in crate::win::user32) const fn rect(left: i32, top: i32, width: i32, height: i32) -> Rect {
    Rect { left, top, right: left.saturating_add(width), bottom: top.saturating_add(height) }
}

/// 試すウィンドウを作ったスレッド。
fn thread() -> kome::ThreadId {
    let [thread] = crate::win::threads::some_threads();
    thread
}

/// 長方形 `window` の、枠の無い隠れたウィンドウ。
pub(in crate::win::user32) fn window(window: Rect, ex_style: u32, family: Family, children: Vec<Hwnd>) -> Window {
    Window {
        atom: 0xC001, thread: thread(), proc_addr: 0, style: 0, ex_style, instance: 0, window, seat: Seat::new(window, false), text: crate::text::Wide::default(), user_data: 0,
        extra: Box::default(), life: Life::Alive, update: crate::win::user32::update::Update::default(), erase: false, unerased: false, size_pending: false, icons: super::super::caption::Icons::default(), ime_status_open: false, border: crate::win::user32::Border::Raw, deactivations: 0, props: Vec::new(), menu: None, scroll: None, system_menu: None,
        shutdown_reason: false,
        cues_hidden: false, family, children, role: Role::Guest,
    }
}

/// 長方形 `rect` の、枠の無い見えるウィンドウ。
fn shown(rect: Rect, family: Family, children: Vec<Hwnd>) -> Window {
    Window { seat: Seat::new(rect, true), ..window(rect, 0, family, children) }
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

proptest! {
    /// 作る・動かす・見せる・隠す・壊すをどの順にしても、gdi32 の面はウィンドウと同じ所にあり、自分と親の全てが見えるときだけ描ける。
    #[test]
    fn the_surfaces_follow_the_windows(moves in proptest::collection::vec(moves(), 0..24)) {
        let mut user = User::new(crate::run::Screen::Xga);
        let mut surfaces = WindowSurfaces::new(crate::run::Screen::Xga);
        let named = |at: u32| Hwnd(at.saturating_mul(2).saturating_add(2));
        let spread = |(left, top, width, height)| rect(left, top, width, height);
        for step in moves {
            match step {
                Move::Open(at, parent, spot, visible) => {
                    let parent = parent.filter(|parent| *parent < at).map(named);
                    if !user.windows.contains_key(&named(at)) && parent.is_none_or(|parent| user.windows.contains_key(&parent)) {
                        let family = parent.map_or(Family::Top, |parent| Family::Child { parent, id: 1 });
                        user.open(&mut surfaces, named(at), Window { seat: Seat::new(spread(spot), visible), ..window(spread(spot), 0, family, Vec::new()) });
                        if let Some(parent) = parent.and_then(|parent| user.windows.get_mut(parent)) {
                            parent.children.push(named(at));
                        }
                    }
                }
                Move::Place(at, spot) => drop(user.place(&mut surfaces, named(at), spread(spot), spread(spot))),
                Move::Show(at, visible) => drop(user.set_visible(&mut surfaces, named(at), if visible { Reach::Shown } else { Reach::Hidden })),
                Move::Close(at) => {
                    if user.windows.get(&named(at)).is_some_and(|window| window.children.is_empty()) {
                        super::super::family::unlink(&mut user, named(at));
                        user.close(&mut surfaces, named(at));
                    }
                }
            }
            for hwnd in (0..4).map(named) {
                let window = user.windows.get(&hwnd);
                prop_assert_eq!(surfaces.origin(hwnd), window.map(|window| (window.client().left, window.client().top)));
                let size = window.filter(|_| super::super::family::shown(&user, hwnd)).map(|window| window.client().size()).filter(|(width, height)| *width > 0 && *height > 0);
                let layout = surfaces.layout(hwnd);
                prop_assert_eq!((layout.width(), layout.height()), size.unwrap_or((0, 0)));
            }
        }
    }
}

/// 動かしたウィンドウの孫まで同じだけ動き、クライアントの大きさだけを替えれば動かない。座標があふれるなら何も変えない。
#[test]
fn placing_a_window_carries_its_children() {
    let mut user = User::new(crate::run::Screen::Xga);
    let mut surfaces = WindowSurfaces::new(crate::run::Screen::Xga);
    user.open(&mut surfaces, Hwnd(2), window(rect(10, 20, 100, 50), 0, Family::Top, vec![Hwnd(4)]));
    user.open(&mut surfaces, Hwnd(4), window(rect(15, 30, 40, 20), 0, Family::Child { parent: Hwnd(2), id: 1 }, vec![Hwnd(6)]));
    user.open(&mut surfaces, Hwnd(6), window(rect(16, 31, 5, 5), 0, Family::Child { parent: Hwnd(4), id: 2 }, Vec::new()));
    let places = |user: &User| [2, 4, 6].map(|hwnd| (user.windows[&Hwnd(hwnd)].window, user.windows[&Hwnd(hwnd)].client()));
    assert_eq!(user.place(&mut surfaces, Hwnd(2), rect(7, 24, 90, 60), rect(8, 25, 80, 50)), Some(()));
    let moved = [(rect(7, 24, 90, 60), rect(8, 25, 80, 50)), (rect(13, 35, 40, 20), rect(13, 35, 40, 20)), (rect(14, 36, 5, 5), rect(14, 36, 5, 5))];
    assert_eq!(places(&user), moved);
    let far = Rect { left: i32::MAX, top: 25, right: i32::MAX, bottom: 30 };
    assert_eq!(user.place(&mut surfaces, Hwnd(2), far, far), None);
    assert_eq!(places(&user), moved);
}

/// ウィンドウ (番号と拡張の様式と家族) を作り、`lifts` の順に動かした後の、それぞれの重なりの順。
fn orders(windows: &[(u32, u32, Family)], lifts: &[(u32, Lift)]) -> Vec<Vec<u32>> {
    let mut user = User::new(crate::run::Screen::Xga);
    let mut surfaces = WindowSurfaces::new(crate::run::Screen::Xga);
    for (hwnd, ex_style, family) in windows {
        user.open(&mut surfaces, Hwnd(*hwnd), window(rect(0, 0, 10, 10), *ex_style, *family, Vec::new()));
        user.fronted(Hwnd(*hwnd), Lift::Created);
    }
    let mut orders = Vec::new();
    for (hwnd, lift) in lifts {
        user.fronted(Hwnd(*hwnd), *lift);
        orders.push(user.desktop.stack.front_first().iter().map(|hwnd| hwnd.0).collect());
    }
    orders
}

/// WS_EX_TOPMOST のウィンドウはいつも他の前にあり、同じ組の中では後から上げたものが前。
#[test]
fn topmost_windows_stay_in_front() {
    let windows = [(2, 0, Family::Top), (4, WS_EX_TOPMOST, Family::Top), (6, 0, Family::Top), (8, WS_EX_TOPMOST, Family::Top)];
    let got = orders(&windows, &[(6, Lift::Group), (2, Lift::Group), (4, Lift::Group), (8, Lift::Alone)]);
    assert_eq!(got, [vec![8, 4, 6, 2], vec![8, 4, 2, 6], vec![4, 8, 2, 6], vec![8, 4, 2, 6]]);
}

/// 組ごと動かすと、持ち主と、同じ持ち主のウィンドウも、今の順のまま続く。作ったウィンドウと、組を残して動かすウィンドウは、それだけが動く。
/// 子は重なりの順に入らない。
#[test]
fn a_lifted_window_brings_its_owner_and_siblings() {
    let owned = |owner| Family::Owned { owner: Hwnd(owner) };
    let windows = [(2, 0, Family::Top), (4, 0, Family::Top), (6, 0, owned(2)), (8, 0, owned(6)), (10, 0, owned(2)), (12, 0, Family::Child { parent: Hwnd(2), id: 1 })];
    let got = orders(&windows, &[(12, Lift::Group), (4, Lift::Group), (6, Lift::Group), (4, Lift::Alone), (2, Lift::Group), (2, Lift::Alone)]);
    let expected = [vec![10, 8, 6, 4, 2], vec![4, 10, 8, 6, 2], vec![8, 6, 10, 2, 4], vec![4, 8, 6, 10, 2], vec![8, 6, 10, 2, 4], vec![2, 8, 6, 10, 4]];
    assert_eq!(got, expected);
}

/// 受け方を測っていない見えるコントロール (枠の Static) の上の点は、捕まえていなければ宛先を決めない (親へ届いたことにしない)。文字の Static は
/// 親へ通し、押しボタンは自分が受ける。子の外と、隠れた子の上は親。見えるゲストのクラスの子の上はその子。
#[test]
fn a_point_over_a_shown_child_finds_its_window() {
    let mut user = User::new(crate::run::Screen::Xga);
    let mut surfaces = WindowSurfaces::new(crate::run::Screen::Xga);
    user.open(&mut surfaces, Hwnd(2), shown(rect(0, 0, 100, 50), Family::Top, vec![Hwnd(4)]));
    user.open(&mut surfaces, Hwnd(4), shown(rect(10, 10, 20, 20), Family::Child { parent: Hwnd(2), id: 1 }, Vec::new()));
    user.raise(Hwnd(2));
    assert_eq!(mouse_target(&user, Point { x: 10, y: 15 }, false).ok(), Some(Some((Hwnd(4), false))));
    let target = |user: &User, x: i32| mouse_target(user, Point { x, y: 15 }, false).ok();
    let mut become_control = |kind: Kind| {
        if let Some(child) = user.windows.get_mut(Hwnd(4)) {
            child.role = Role::Control(Control::new(kind, 0));
        }
        target(&user, 10)
    };
    assert_eq!(become_control(Kind::TextStatic), Some(Some((Hwnd(2), false))));
    assert_eq!(become_control(Kind::PushButton { default: false }), Some(Some((Hwnd(4), false))));
    assert_eq!(become_control(Kind::FrameStatic), None);
    assert_eq!([target(&user, 9), target(&user, 10), target(&user, 30), target(&user, 100)], [Some(Some((Hwnd(2), false))), None, Some(Some((Hwnd(2), false))), Some(None)]);
    user.desktop.capture = Some(Hwnd(2));
    assert_eq!(target(&user, 10), Some(Some((Hwnd(2), true))));
    user.desktop.capture = None;
    assert!(user.set_visible(&mut surfaces, Hwnd(4), Reach::Hidden).is_some());
    assert_eq!(target(&user, 10), Some(Some((Hwnd(2), false))));
}

/// 前面にいないプロセスの SetWindowPos(HWND_TOP) は、見えるウィンドウのすぐ上で止まり、見えるものが無ければ持ち主を寄せるだけ
/// (guest/raiseback.golden の background と guest/enumthread.golden の hidden.raise)。
#[test]
fn a_background_lift_stops_at_the_shown_window() {
    let mut user = User::new(crate::run::Screen::Xga);
    let mut surfaces = WindowSurfaces::new(crate::run::Screen::Xga);
    let mut make = |user: &mut User, hwnd: u32, family: Family, visible: bool| {
        user.open(&mut surfaces, Hwnd(hwnd), window(rect(0, 0, 10, 10), 0, family, Vec::new()));
        user.set_visible(&mut surfaces, Hwnd(hwnd), if visible { Reach::Shown } else { Reach::Hidden });
        user.lifted(Hwnd(hwnd), Lift::Created);
    };
    let order = |user: &User| user.desktop.stack.front_first().iter().map(|hwnd| hwnd.0).collect::<Vec<_>>();
    make(&mut user, 2, Family::Top, false);
    make(&mut user, 4, Family::Top, false);
    make(&mut user, 6, Family::Owned { owner: Hwnd(2) }, false);
    assert_eq!(order(&user), [6, 4, 2]);
    user.lifted(Hwnd(2), Lift::Group);
    assert_eq!(order(&user), [6, 4, 2]);
    user.lifted(Hwnd(6), Lift::Group);
    assert_eq!(order(&user), [6, 2, 4]);
    make(&mut user, 8, Family::Top, true);
    user.lifted(Hwnd(4), Lift::Group);
    assert_eq!(order(&user), [4, 8, 6, 2]);
    user.lifted(Hwnd(2), Lift::Group);
    assert_eq!(order(&user), [4, 6, 2, 8]);
    make(&mut user, 10, Family::Top, false);
    assert_eq!(order(&user), [4, 6, 2, 10, 8]);
}

/// 大きいアイコンから作った小さいアイコンは、持つウィンドウがある間だけ見分け、0 は見分けない。
#[test]
fn a_made_icon_is_known_while_its_window_lives() {
    let mut user = User::new(crate::run::Screen::Xga);
    let mut surfaces = WindowSurfaces::new(crate::run::Screen::Xga);
    let made = user.cursors.make_icon().unwrap();
    let mut owner = window(rect(0, 0, 10, 10), 0, Family::Top, Vec::new());
    owner.icons = owner.icons.made(core::num::NonZeroU32::new(made.0).unwrap());
    user.open(&mut surfaces, Hwnd(2), owner);
    let known = |user: &User, handle| crate::win::user32::caption::made(user, handle);
    assert!(known(&user, made) && !known(&user, crate::win::user32::cursor::Hcursor(0)));
    user.close(&mut surfaces, Hwnd(2));
    assert!(!known(&user, made));
}
