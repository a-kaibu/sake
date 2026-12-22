//! 入力の宛先の規則、前面と活性の変え方、走査コードごとのキーの出来事。ウィンドウの検索とメッセージの配りは範囲外。

use super::activation::Activation;
use super::scans::{Scans, dik};
use crate::host::Scan;
use crate::win::user32::Hwnd;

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

/// 画面の内へ収めた点は画面の内にあり、内の点は動かず、外の軸は近い端になる。
#[kani::proof]
#[kani::unwind(1)]
fn user_cursor_on_screen() {
    let (x, y): (i32, i32) = (kani::any(), kani::any());
    let at = super::on_screen(x, y);
    let screen = crate::win::user32::monitors::screen();
    assert!(screen.contains(at.x, at.y));
    if screen.contains(x, y) {
        assert_eq!((at.x, at.y), (x, y));
    }
    assert!(x >= 0 || at.x == 0);
    assert!(y < screen.bottom || at.y == screen.bottom - 1);
}

/// GetActiveWindow は呼んだスレッドの活性のウィンドウだけを返す。任意のハンドル。
#[kani::proof]
#[kani::unwind(1)]
fn user_active_word() {
    let (hwnd, own): (u32, bool) = (kani::any(), kani::any());
    let word = super::api::active_word(Some(Hwnd(hwnd)), own);
    assert_eq!(word, if own { hwnd } else { 0 });
    assert_eq!(super::api::active_word(None, own), 0);
}

/// 任意の捕まえたウィンドウと点の下のウィンドウで、宛先が Windows 実機の規則 (guest/capture.golden) の通りで、見える子の上だけを断ること。
#[kani::proof]
#[kani::unwind(1)]
fn user_mouse_aim() {
    let (captured, inside, held, child): (bool, bool, bool, bool) = kani::any();
    let (owner, front) = (Hwnd(kani::any()), Hwnd(kani::any()));
    let found = super::aim(captured.then_some(owner), inside.then_some(front), held, child);
    let refused = !captured && inside && child;
    assert_eq!(found.is_err(), refused);
    if let Ok(target) = found {
        let owned = captured && (inside || held);
        assert_eq!(target.is_some(), owned || !captured && inside);
        assert!(target.is_none_or(|(hwnd, mark)| mark == owned && hwnd == if owned { owner } else { front }));
    }
}
