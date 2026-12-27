//! Z 順の前後と、他の試験の使う小さいウィンドウの作り方。

use sake_gdi32::windowed::{Reach, WindowSurfaces};

use crate::control::{Control, Kind};
use crate::input::mouse_target;

use crate::frame::WS_EX_TOPMOST;
use crate::stacking::Lift;
use crate::{Family, Hwnd, Life, NewWindow, Point, Rect, Role, User};

/// 長方形 (左, 上, 幅, 高さ)。
pub(crate) const fn rect(left: i32, top: i32, width: i32, height: i32) -> Rect {
    Rect { left, top, right: left.saturating_add(width), bottom: top.saturating_add(height) }
}

/// 試すウィンドウを作ったスレッド。
fn thread() -> kome::ThreadId {
    let [thread] = sake_testkit::some_threads().unwrap();
    thread
}

/// 長方形 `window` の、枠の無い隠れたウィンドウ。
pub(crate) fn window(window: Rect, ex_style: u32, family: Family, children: Vec<Hwnd>) -> NewWindow {
    NewWindow {
        atom: 0xC001, thread: thread(), proc_addr: 0, style: 0, ex_style, instance: 0, window, client: window, visible: false, text: sake::text::Wide::default(),
        life: Life::Alive, family, children,
    }
}

/// 長方形 `rect` の、枠の無い見えるウィンドウ。
fn shown(rect: Rect, family: Family, children: Vec<Hwnd>) -> NewWindow {
    NewWindow { visible: true, ..window(rect, 0, family, children) }
}

/// ウィンドウ (番号と拡張の様式と家族) を作り、`lifts` の順に動かした後の、それぞれの重なりの順。
fn orders(windows: &[(u32, u32, Family)], lifts: &[(u32, Lift)]) -> Vec<Vec<u32>> {
    let mut user = User::new(sake::run::Screen::Xga);
    let mut surfaces = WindowSurfaces::new(sake::run::Screen::Xga);
    for (hwnd, ex_style, family) in windows {
        user.open(&mut surfaces, Hwnd(*hwnd), window(rect(0, 0, 10, 10), *ex_style, *family, Vec::new()), Role::Guest.into());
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
    let mut user = User::new(sake::run::Screen::Xga);
    let mut surfaces = WindowSurfaces::new(sake::run::Screen::Xga);
    user.open(&mut surfaces, Hwnd(2), shown(rect(0, 0, 100, 50), Family::Top, vec![Hwnd(4)]), Role::Guest.into());
    user.open(&mut surfaces, Hwnd(4), shown(rect(10, 10, 20, 20), Family::Child { parent: Hwnd(2), id: 1 }, Vec::new()), Role::Guest.into());
    user.raise(Hwnd(2));
    assert_eq!(mouse_target(&user, Point { x: 10, y: 15 }, false).ok(), Some(Some((Hwnd(4), false))));
    let target = |user: &User, x: i32| mouse_target(user, Point { x, y: 15 }, false).ok();
    let mut become_control = |kind: Kind| {
        user.roles.put(Hwnd(4), Role::Control(Control::new(kind, 0)));
        target(&user, 10)
    };
    assert_eq!(become_control(Kind::TextStatic), Some(Some((Hwnd(2), false))));
    assert_eq!(become_control(Kind::PushButton { default: false }), Some(Some((Hwnd(4), false))));
    assert_eq!(become_control(Kind::FrameStatic), None);
    assert_eq!([target(&user, 9), target(&user, 10), target(&user, 30), target(&user, 100)], [Some(Some((Hwnd(2), false))), None, Some(Some((Hwnd(2), false))), Some(None)]);
    user.desktop.capture = Some(Hwnd(2));
    assert_eq!(target(&user, 10), Some(Some((Hwnd(2), true))));
    user.desktop.capture = None;
    assert!(user.windows.set_visible(&mut surfaces, Hwnd(4), Reach::Hidden).is_some());
    assert_eq!(target(&user, 10), Some(Some((Hwnd(2), false))));
}

/// 前面にいないプロセスの SetWindowPos(HWND_TOP) は、見えるウィンドウのすぐ上で止まり、見えるものが無ければ持ち主を寄せるだけ
/// (guest/raiseback.golden の background と guest/enumthread.golden の hidden.raise)。
#[test]
fn a_background_lift_stops_at_the_shown_window() {
    let mut user = User::new(sake::run::Screen::Xga);
    let mut surfaces = WindowSurfaces::new(sake::run::Screen::Xga);
    let mut make = |user: &mut User, hwnd: u32, family: Family, visible: bool| {
        user.open(&mut surfaces, Hwnd(hwnd), window(rect(0, 0, 10, 10), 0, family, Vec::new()), Role::Guest.into());
        user.windows.set_visible(&mut surfaces, Hwnd(hwnd), if visible { Reach::Shown } else { Reach::Hidden });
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
    let mut user = User::new(sake::run::Screen::Xga);
    let mut surfaces = WindowSurfaces::new(sake::run::Screen::Xga);
    let made = user.cursors.make_icon().unwrap();
    user.open(&mut surfaces, Hwnd(2), window(rect(0, 0, 10, 10), 0, Family::Top, Vec::new()), Role::Guest.into());
    let icons = user.caption_icons.of(Hwnd(2)).made(core::num::NonZeroU32::new(made.0).unwrap());
    user.caption_icons.keep(Hwnd(2), icons);
    assert!(user.caption_icons.is_made(made.0) && !user.caption_icons.is_made(0));
    assert_eq!(user.forget(&mut surfaces, Hwnd(2)), Some(Vec::new()));
    assert!(!user.caption_icons.is_made(made.0));
}
