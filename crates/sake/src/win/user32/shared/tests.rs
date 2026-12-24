//! 子が親の面に描く場所と、子を連れて動くウィンドウと、Z 順の前後。

use super::{Shared, run};
use crate::host::Shown;
use crate::win::drawing::Drawing;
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
        atom: 0xC001, thread: thread(), proc_addr: 0, style: 0, ex_style, instance: 0, window, client: window, text: crate::text::Wide::default(), user_data: 0,
        extra: Box::default(), life: Life::Alive, visible: false, update: crate::win::user32::update::Update::default(), erase: false, unerased: false,
        canvas: crate::win::user32::canvas::Canvas::default(),
        drawn: crate::win::user32::canvas::Drawn::default(), size_pending: false, caption_icons_asked: false, ime_status_open: false, border: crate::win::user32::Border::Raw, deactivations: 0, props: Vec::new(), menu: None, scroll: None, title_icons: crate::win::user32::title_icons::TitleIcons::default(), system_menu: None,
        shutdown_reason: false, family, children, role: Role::Guest,
    }
}

/// 動かしたウィンドウの孫まで同じだけ動き、クライアントの大きさだけを替えれば動かない。座標があふれるなら何も変えない。
#[test]
fn placing_a_window_carries_its_children() {
    let mut user = User::new(crate::run::Screen::Xga);
    user.windows.insert(Hwnd(2), window(rect(10, 20, 100, 50), 0, Family::Top, vec![Hwnd(4)]));
    user.windows.insert(Hwnd(4), window(rect(15, 30, 40, 20), 0, Family::Child { parent: Hwnd(2), id: 1 }, vec![Hwnd(6)]));
    user.windows.insert(Hwnd(6), window(rect(16, 31, 5, 5), 0, Family::Child { parent: Hwnd(4), id: 2 }, Vec::new()));
    let places = |user: &User| [2, 4, 6].map(|hwnd| (user.windows[&Hwnd(hwnd)].window, user.windows[&Hwnd(hwnd)].client));
    assert_eq!(user.place(Hwnd(2), rect(7, 24, 90, 60), rect(8, 25, 80, 50)), Some(()));
    let moved = [(rect(7, 24, 90, 60), rect(8, 25, 80, 50)), (rect(13, 35, 40, 20), rect(13, 35, 40, 20)), (rect(14, 36, 5, 5), rect(14, 36, 5, 5))];
    assert_eq!(places(&user), moved);
    let far = Rect { left: i32::MAX, top: 25, right: i32::MAX, bottom: 30 };
    assert_eq!(user.place(Hwnd(2), far, far), None);
    assert_eq!(places(&user), moved);
}

/// ウィンドウ (番号と拡張の様式と家族) を作り、`lifts` の順に動かした後の、それぞれの重なりの順。
fn orders(windows: &[(u32, u32, Family)], lifts: &[(u32, Lift)]) -> Vec<Vec<u32>> {
    let mut user = User::new(crate::run::Screen::Xga);
    for (hwnd, ex_style, family) in windows {
        user.windows.insert(Hwnd(*hwnd), window(rect(0, 0, 10, 10), *ex_style, *family, Vec::new()));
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
    user.windows.insert(Hwnd(2), Window { visible: true, ..window(rect(0, 0, 100, 50), 0, Family::Top, vec![Hwnd(4)]) });
    user.windows.insert(Hwnd(4), Window { visible: true, ..window(rect(10, 10, 20, 20), 0, Family::Child { parent: Hwnd(2), id: 1 }, Vec::new()) });
    user.raise(Hwnd(2));
    assert_eq!(mouse_target(&user, Point { x: 10, y: 15 }, false).ok(), Some(Some((Hwnd(4), false))));
    let target = |user: &User, x: i32| mouse_target(user, Point { x, y: 15 }, false).ok();
    let mut become_control = |kind: Kind| {
        if let Some(child) = user.windows.get_mut(&Hwnd(4)) {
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
    if let Some(child) = user.windows.get_mut(&Hwnd(4)) {
        child.visible = false;
    }
    assert_eq!(target(&user, 10), Some(Some((Hwnd(2), false))));
}

/// 点ごとの定義で作った親の面と子の写しが、行の切れでまとめて写したものと、はみ出しと負の位置も含めて一致する。
#[test]
fn a_child_row_maps_pixel_by_pixel() {
    for root_size in [(1i64, 1i64), (4, 3), (6, 5)] {
        for size in [(1i64, 1i64), (3, 2), (7, 6)] {
            for across in -8..8i64 {
                for down in -7..7i64 {
                    let narrow = |(width, height): (i64, i64)| (u32::try_from(width).unwrap(), u32::try_from(height).unwrap());
                    let shared = Shared { root: Hwnd(2), offset: (across, down), size: narrow(size), root_size: narrow(root_size) };
                    let pixel = |value: i64| u32::try_from(value).unwrap().to_le_bytes();
                    let inside = |x: i64, y: i64, (width, height): (i64, i64)| x >= 0 && y >= 0 && x < width && y < height;
                    let mut surface: Vec<u8> = (0..root_size.0 * root_size.1).flat_map(|at| pixel(at + 1)).collect();
                    let lifted: Vec<u8> = (0..size.1).flat_map(|y| (0..size.0).map(move |x| (x, y))).flat_map(|(x, y)| {
                        let (rx, ry) = (across + x, down + y);
                        pixel(if inside(rx, ry, root_size) { ry * root_size.0 + rx + 1 } else { 0 })
                    }).collect();
                    assert_eq!(shared.lift(&surface, 0..lifted.len()), lifted);
                    // 行の途中から行の途中までの範囲も、全体の写しのその範囲。
                    for range in [0..4, 4..lifted.len(), lifted.len() / 3..lifted.len() * 2 / 3, lifted.len()..lifted.len()] {
                        assert_eq!(shared.lift(&surface, range.clone()), lifted.get(range).unwrap_or_default());
                    }
                    let drawn: Vec<u8> = (0..size.0 * size.1).flat_map(|at| pixel(at + 1000)).collect();
                    let expected: Vec<u8> = (0..root_size.1).flat_map(|y| (0..root_size.0).map(move |x| (x, y))).flat_map(|(x, y)| {
                        let (cx, cy) = (x - across, y - down);
                        pixel(if inside(cx, cy, size) { cy * size.0 + cx + 1000 } else { y * root_size.0 + x + 1 })
                    }).collect();
                    let mut covered = surface.clone();
                    shared.lower(&mut surface, &drawn);
                    assert_eq!(surface, expected);
                    let mut last = None;
                    shared.rows(&mut covered, |y, left, to| {
                        assert!(last < Some(y), "行は上から順に一度ずつ");
                        last = Some(y);
                        let from = (y * usize::try_from(size.0).unwrap() + left) * 4;
                        to.copy_from_slice(&drawn[from..from + to.len()]);
                    });
                    assert_eq!(covered, expected);
                }
            }
        }
    }
}

/// 子か親の外の行と、横に重ならない子は一切れも無い。
#[test]
fn rows_outside_either_surface_are_refused() {
    assert_eq!(run((4, 4), (0, 0), (4, 4), 4), None);
    assert_eq!(run((4, 4), (0, 0), (4, 4), -1), None);
    assert_eq!(run((4, 4), (0, -2), (4, 4), 1), None);
    assert_eq!(run((4, 4), (4, 0), (4, 4), 0), None);
    assert_eq!(run((4, 4), (-4, 0), (4, 4), 0), None);
}

/// 幅 3・高さ 2 の親と、その二列目からの幅 `width`・高さ 1 の子。
fn parent_and_child(width: i32) -> User {
    let mut user = User::new(crate::run::Screen::Xga);
    user.windows.insert(Hwnd(2), window(rect(10, 20, 3, 2), 0, Family::Top, vec![Hwnd(4)]));
    user.windows.insert(Hwnd(4), window(rect(12, 20, width, 1), 0, Family::Child { parent: Hwnd(2), id: 1 }, Vec::new()));
    user
}

/// 子に描いた画素は、いちばん上の親の面の子の所に入り、親をホストへ見せるときに一度だけ渡る。親の外と拒んだ描き方は残らない。
#[test]
fn a_child_draws_on_the_surface_the_host_sees() {
    let mut user = parent_and_child(2);
    assert_eq!(user.take_drawn(Hwnd(2)), None);
    assert_eq!(user.draw(Hwnd(4), |pixels| { pixels.fill(9); Err::<(), u8>(7) }), Some(Err(7)));
    assert_eq!(user.take_drawn(Hwnd(2)), None);
    assert_eq!(user.draw(Hwnd(4), |pixels| { *pixels = vec![5; 8]; Ok::<(), u8>(()) }), Some(Ok(())));
    assert_eq!(user.pixels_in(Hwnd(4), 0..8), Some(vec![5, 5, 5, 5, 0, 0, 0, 0]));
    assert_eq!((user.pixels_in(Hwnd(4), 2..6), user.pixels_in(Hwnd(6), 0..1)), (Some(vec![5, 5, 0, 0]), None));
    let mut expected = vec![0; 24];
    expected[8..12].fill(5);
    assert_eq!(user.take_drawn(Hwnd(2)), Some(Shown::Pixels(expected)));
    assert_eq!(user.take_drawn(Hwnd(2)), None);
    assert_eq!(user.draw(Hwnd(6), |_| Ok::<(), u8>(())), None);
    // 全ての画素を直に書く道も、同じ面の同じ所に書いて印を付ける。子の二行目は親の面の外なので呼ばれない。
    let mut calls = Vec::new();
    assert_eq!(user.cover(Hwnd(4), |row, left, pixels| { calls.push((row, left, pixels.len())); pixels.fill(6); }), Some(()));
    let mut expected = vec![0; 24];
    expected[8..12].fill(6);
    assert_eq!((user.take_drawn(Hwnd(2)), calls), (Some(Shown::Pixels(expected)), vec![(0, 0, 4)]));
    assert_eq!(user.cover(Hwnd(2), |_, _, pixels| pixels.fill(1)), Some(()));
    assert_eq!(user.take_drawn(Hwnd(2)), Some(Shown::Pixels(vec![1; 24])));
    assert_eq!(user.cover(Hwnd(6), |_, _, _| {}), None);
}

/// 見せた面は命令の列のままホストへ渡り、読むか書くときに初めて塗る。子に見せた面は親の面の子の所に入る。大きさの違う画面は長さを合わせる。
#[test]
fn a_hung_drawing_is_painted_when_read() {
    let mut user = parent_and_child(1);
    let filled = |width, height, color| {
        let mut drawing = Drawing::new(width, height, false);
        drawing.fill(crate::win::geom::Rect { left: 0, top: 0, right: u32::from(width), bottom: u32::from(height) }, color);
        drawing.shown()
    };
    assert_eq!(user.hang(Hwnd(6), filled(3, 2, 1)), None);
    assert_eq!(user.hang(Hwnd(2), filled(3, 2, 0xFF03_0201)), Some(()));
    let shown = user.take_drawn(Hwnd(2)).unwrap();
    assert!(matches!(shown, Shown::Drawing(_)));
    assert_eq!((shown.bytes(), &*shown.pixels()), (24, [1, 2, 3, 0].repeat(6).as_slice()));
    assert_eq!(shown.clone().sized(24), shown);
    assert_eq!(shown.sized(28), Shown::Pixels([[1, 2, 3, 0].repeat(6), vec![0; 4]].concat()));
    assert_eq!(Shown::Pixels(vec![1; 8]).sized(4), Shown::Pixels(vec![1; 4]));
    assert_eq!(user.pixels_in(Hwnd(2), 0..24), Some([1, 2, 3, 0].repeat(6)));
    assert_eq!(user.take_drawn(Hwnd(2)), None);
    assert_eq!(user.hang(Hwnd(2), filled(3, 2, 0)), Some(()));
    assert_eq!(user.hang(Hwnd(4), filled(1, 1, 5)), Some(()));
    let mut expected = vec![0; 24];
    expected[8] = 5;
    assert_eq!(user.take_drawn(Hwnd(2)), Some(Shown::Pixels(expected)));
}

/// 見せた後で場所か大きさの変わった面は、描いてあれば同じ画素をもう一度渡し、描いていなければ渡さない。
#[test]
fn a_moved_form_is_shown_again() {
    let mut user = User::new(crate::run::Screen::Xga);
    user.windows.insert(Hwnd(2), window(rect(0, 0, 1, 1), 0, Family::Top, Vec::new()));
    user.redraw_same(Hwnd(2));
    user.redraw_same(Hwnd(4));
    assert_eq!(user.take_drawn(Hwnd(2)), None);
    assert_eq!(user.draw(Hwnd(2), |pixels| { pixels.fill(7); Ok::<(), u8>(()) }), Some(Ok(())));
    assert_eq!(user.take_drawn(Hwnd(2)), Some(Shown::Pixels(vec![7; 4])));
    user.redraw_same(Hwnd(2));
    assert_eq!(user.take_drawn(Hwnd(2)), Some(Shown::Pixels(vec![7; 4])));
}

/// 前面にいないプロセスの SetWindowPos(HWND_TOP) は、見えるウィンドウのすぐ上で止まり、見えるものが無ければ持ち主を寄せるだけ
/// (guest/raiseback.golden の background と guest/enumthread.golden の hidden.raise)。
#[test]
fn a_background_lift_stops_at_the_shown_window() {
    let mut user = User::new(crate::run::Screen::Xga);
    let make = |user: &mut User, hwnd: u32, family: Family, visible: bool| {
        user.windows.insert(Hwnd(hwnd), window(rect(0, 0, 10, 10), 0, family, Vec::new()));
        if let Some(window) = user.windows.get_mut(&Hwnd(hwnd)) {
            window.visible = visible;
        }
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
    let made = user.cursors.make_icon().unwrap();
    let mut owner = window(rect(0, 0, 10, 10), 0, Family::Top, Vec::new());
    owner.title_icons = owner.title_icons.with_made(made.0);
    user.windows.insert(Hwnd(2), owner);
    let known = |user: &User, handle| crate::win::user32::title_icons::made(user, handle);
    assert!(known(&user, made) && !known(&user, crate::win::user32::cursor::Hcursor(0)));
    user.windows.remove(&Hwnd(2));
    assert!(!known(&user, made));
}
