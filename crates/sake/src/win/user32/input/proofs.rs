//! 入力の宛先の規則、前面と活性の変え方、走査コードごとのキーの出来事。メッセージの配りは範囲外。

use super::activation::Activation;
use super::scans::{Scans, dik};
use crate::host::Scan;
use crate::win::cases::User32Case;
use crate::win::user32::{Hwnd, Point};

/// 画面の内へ収めた点は画面の内にあり、内の点は動かず、外の軸は近い端になる。
#[kani::proof]
#[kani::unwind(1)]
fn user_cursor_on_screen() {
    let (x, y): (i32, i32) = (kani::any(), kani::any());
    let size = if kani::any() { crate::run::Screen::Xga } else { crate::run::Screen::Hd };
    let at = super::on_screen(size, x, y);
    let screen = crate::win::user32::desktop::desktop_rect(size);
    assert!(screen.contains(at.x, at.y));
    if screen.contains(x, y) {
        assert_eq!((at.x, at.y), (x, y));
    }
    assert!(x >= 0 || at.x == 0);
    assert!(y < screen.bottom || at.y == screen.bottom - 1);
}

/// 前面と活性の変え方のどの三つの並びでも、前面は活性のウィンドウか無く、前面でない印は活性のウィンドウがあるときだけ立つ。
/// 任意のハンドルと、七つの変え方から任意の三つ。
#[kani::proof]
#[kani::unwind(4)]
fn user_activation_changes() {
    let mut activation = Activation::default();
    assert_eq!((activation.focused(), activation.active(), activation.behind()), (true, None, false));
    for _ in 0..3 {
        let before = activation.clone();
        let hwnd = Hwnd(kani::any());
        match kani::any::<u8>() {
            0 => {
                let focused: bool = kani::any();
                activation.set_focused(focused);
                assert_eq!((activation.focused(), activation.active(), activation.behind()), (focused, before.active(), before.behind()));
            }
            1 => {
                activation.activate(hwnd);
                assert_eq!((activation.active(), activation.behind()), (Some(hwnd), false));
            }
            2 => {
                activation.activate_behind(hwnd);
                assert_eq!((activation.active(), activation.behind()), (Some(hwnd), true));
            }
            3 => {
                activation.bring_front();
                assert_eq!((activation.active(), activation.behind()), (before.active(), false));
            }
            4 => {
                activation.announce(hwnd);
                assert_eq!((activation.active(), activation.behind()), (before.active(), before.behind()));
                assert_eq!(activation.coming(), if before.active().is_none() { Some(hwnd) } else { None });
            }
            5 => {
                activation.withdraw(hwnd);
                assert_eq!((activation.active(), activation.behind()), (before.active(), before.behind()));
                assert_eq!(activation.coming(), before.coming().filter(|coming| *coming != hwnd));
            }
            _ => {
                activation.deactivate();
                assert_eq!((activation.active(), activation.behind()), (None, false));
            }
        }
        let foreground = activation.foreground();
        assert_eq!(foreground, if activation.focused() && !activation.behind() { activation.active() } else { None });
        assert!(!activation.behind() || activation.active().is_some());
        assert!(activation.coming().is_none() || activation.active().is_none());
        assert_eq!(activation.other_app_front(), activation.focused() && activation.active().is_none() && activation.coming().is_none());
    }
}

/// 走査コードの全ての値: 右の Shift の四つの形は 0x36、偽の Shift だけが番号を持たず、他は拡張キーかどうかを最上位のビットに足す。
#[kani::proof]
#[kani::unwind(1)]
fn user_scan_numbers() {
    let scan = Scan { code: kani::any(), extended: kani::any() };
    let expected = match scan.code {
        0x36 | 0xB6 => Some(0x36),
        0x2A if scan.extended => None,
        code => Some(if scan.extended { code | 0x80 } else { code }),
    };
    assert_eq!(dik(scan), expected);
}

/// 任意の二つの出来事と任意の境: 境の後の最後の出来事が押したものである番号だけが 0x80。任意の一つの番号で比べる。
#[kani::proof]
#[kani::unwind(257)]
fn user_scan_events() {
    let mut scans = Scans::default();
    let index: u8 = kani::any();
    let since: u64 = kani::any();
    let mut expected = 0;
    for at in 1..=2 {
        let scan = Scan { code: kani::any(), extended: kani::any() };
        let down: bool = kani::any();
        scans.press(scan, down);
        assert_eq!(scans.events(), at);
        if dik(scan) == Some(index) {
            expected = if down && at > since { 0x80 } else { 0 };
        }
    }
    assert_eq!(scans.since(since).get(usize::from(index)), Some(&expected));
}

/// 任意の捕まえたウィンドウと点の下のウィンドウで、宛先が Windows 実機の規則 (guest/capture.golden) の通りで、受け方を測っていない子の上は拒むこと。
#[kani::proof]
#[kani::unwind(1)]
fn user_mouse_aim() {
    let (captured, inside, held, child): (bool, bool, bool, bool) = kani::any();
    let (owner, front) = (Hwnd(kani::any()), Hwnd(kani::any()));
    let owned = captured && (inside || held);
    match super::target::aim(captured.then_some(owner), inside.then_some(front), held, child) {
        Err(case) => assert!(case == User32Case::MouseOverChild && !captured && inside && child),
        Ok(target) => {
            assert_eq!(target.is_some(), owned || !captured && inside);
            assert!(target.is_none_or(|(hwnd, mark)| mark == owned && if owned { hwnd == owner } else { hwnd == front && !child }));
        }
    }
}

/// 任意の二つの動き: ホストの位置の差 (dinput.dll の読む動き) と相対の動きは同じ合計に足され、読んだ合計からの差は、読んだ後の動きだけになる。
#[kani::proof]
#[kani::unwind(1)]
fn user_pointer_travel() {
    use super::pointer::{Pointer, Travel, unaccelerated};
    let start = Point { x: kani::any(), y: kani::any() };
    let mut pointer = Pointer::new(start);
    let to = Point { x: kani::any(), y: kani::any() };
    let more = Travel { x: kani::any(), y: kani::any(), wheel: kani::any() };
    pointer.host_moved(to);
    let read = pointer.travel();
    assert_eq!(read, Travel { x: unaccelerated(to.x.wrapping_sub(start.x)), y: unaccelerated(to.y.wrapping_sub(start.y)), wheel: 0 });
    pointer.moved(more);
    assert_eq!(pointer.travel().since(read), more);
    let next = Point { x: kani::any(), y: kani::any() };
    pointer.host_moved(next);
    let left = pointer.travel().since(read.and(more));
    let expected = Travel { x: unaccelerated(next.x.wrapping_sub(to.x)), y: unaccelerated(next.y.wrapping_sub(to.y)), wheel: 0 };
    assert_eq!(left, expected);
}

/// 全ての動き: 6 画素までは変わらず、越えれば向きを保って大きさが半分 (切り捨て) になる。
#[kani::proof]
#[kani::unwind(1)]
fn user_pointer_unaccelerated() {
    let moved: i32 = kani::any();
    let read = super::pointer::unaccelerated(moved);
    if moved >= -6 && moved <= 6 {
        assert_eq!(read, moved);
    } else {
        assert_eq!(read.unsigned_abs(), moved.unsigned_abs() >> 1);
        assert_eq!(read < 0, moved < 0);
    }
}

/// 任意の二つのボタンの出来事: 最後の出来事が押したものであるボタンだけが 0x80。
#[kani::proof]
#[kani::unwind(4)]
fn user_pointer_buttons() {
    use super::pointer::{Pointer, slot};
    use crate::host::Button;
    let any = || match kani::any::<u8>() {
        0 => Button::Left,
        1 => Button::Right,
        _ => Button::Middle,
    };
    let mut pointer = Pointer::new(Point { x: 0, y: 0 });
    let mut expected = [0u8; 3];
    for _ in 0..2 {
        let button = any();
        let down: bool = kani::any();
        pointer.press(button, down);
        let state = if down { 0x80 } else { 0 };
        match button {
            Button::Left => expected[0] = state,
            Button::Right => expected[1] = state,
            Button::Middle => expected[2] = state,
        }
        assert!(slot(button) < 3);
    }
    assert_eq!(pointer.buttons(), expected);
}

/// 全ての座標と画面の長さ: 画素は、65536 に分けた画面でその座標の入る一つで、画面の内にある。
#[kani::proof]
#[kani::unwind(1)]
fn user_absolute_pixel() {
    use super::pointer::absolute_pixel;
    let at: i32 = kani::any();
    let extent: i32 = kani::any();
    let answer = absolute_pixel(at, extent);
    assert_eq!(answer.is_some(), at >= 0 && at <= 65535);
    if let Some(pixel) = answer {
        let product = i64::from(at) * i64::from(extent);
        assert!(i64::from(pixel) * 65536 <= product && product < (i64::from(pixel) + 1) * 65536);
    }
}
