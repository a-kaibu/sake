//! 前面と活性の版と、走査コードごとのキーの出来事。ウィンドウの検索とメッセージの配りは範囲外。

use super::activation::Activation;
use super::scans::{Scans, dik};
use crate::host::Scan;
use crate::win::user32::{Hwnd, Point};

/// 前面と活性の変え方のどの三つの並びでも、版は前面のウィンドウが変わったときだけ一つ進み、前面は活性のウィンドウか無い。
/// 任意のハンドルと、五つの変え方から任意の三つ。
#[kani::proof]
#[kani::unwind(4)]
fn user_activation_epoch() {
    let mut activation = Activation::default();
    assert_eq!((activation.focused(), activation.active(), activation.behind(), activation.epoch()), (true, None, false, 0));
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
            _ => {
                activation.deactivate();
                assert_eq!((activation.active(), activation.behind()), (None, false));
            }
        }
        let foreground = activation.foreground();
        assert_eq!(foreground, if activation.focused() && !activation.behind() { activation.active() } else { None });
        assert_eq!(activation.epoch(), before.epoch() + u64::from(foreground != before.foreground()));
    }
}

/// 走査コードの全ての値: 番号は、拡張キーかどうかを最上位のビットに持つ下の 7 ビットで、F24 だけが 0。
#[kani::proof]
#[kani::unwind(1)]
fn user_scan_numbers() {
    let scan = Scan { code: kani::any(), extended: kani::any() };
    let number = dik(scan);
    if scan.code == 0x76 && !scan.extended {
        assert_eq!(number, 0);
    } else {
        assert_eq!(number & 0x7F, scan.code & 0x7F);
        assert_eq!(number & 0x80 != 0, scan.extended || scan.code & 0x80 != 0);
    }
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
        if dik(scan) == index {
            expected = if down && at > since { 0x80 } else { 0 };
        }
    }
    assert_eq!(scans.since(since).get(usize::from(index)), Some(&expected));
}

/// 任意の二つの動き: ホストの位置の差と相対の動きは同じ合計に足され、読んだ合計からの差は、読んだ後の動きだけになる。
#[kani::proof]
#[kani::unwind(1)]
fn user_pointer_travel() {
    use super::pointer::{Pointer, Travel};
    let mut pointer = Pointer::default();
    let to = Point { x: kani::any(), y: kani::any() };
    let more = Travel { x: kani::any(), y: kani::any(), wheel: kani::any() };
    pointer.host_moved(to);
    let read = pointer.travel();
    pointer.moved(more);
    assert_eq!(pointer.travel().since(read), more);
    let next = Point { x: kani::any(), y: kani::any() };
    pointer.host_moved(next);
    let left = pointer.travel().since(read.and(more));
    assert_eq!((to.x.wrapping_add(left.x), to.y.wrapping_add(left.y), left.wheel), (next.x, next.y, 0));
}

/// 任意の二つのボタンの出来事と任意の境: 境の後の最後の出来事が押したものであるボタンだけが 0x80。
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
    let mut pointer = Pointer::default();
    let since: u64 = kani::any();
    let mut expected = [0u8; 3];
    for at in 1..=2 {
        let button = any();
        let down: bool = kani::any();
        pointer.press(button, down);
        assert_eq!(pointer.events(), at);
        let state = if down && at > since { 0x80 } else { 0 };
        match button {
            Button::Left => expected[0] = state,
            Button::Right => expected[1] = state,
            Button::Middle => expected[2] = state,
        }
        assert!(slot(button) < 3);
    }
    assert_eq!(pointer.since(since), expected);
}
