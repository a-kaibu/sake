//! 配る先の全ての値。

use super::{BLINK_ID, BLINK_PROC, Destination, Posted, Refusal, Registration, Route, WM_SYSTIMER, WM_TIMER, blinks, route};

/// 配られたメッセージは、番号と wParam と lParam の全てが点滅のものだけが点滅。
#[kani::proof]
#[kani::unwind(1)]
fn user_caret_blink_message() {
    let [message, wparam, lparam]: [u32; 3] = kani::any();
    assert_eq!(blinks(Posted { hwnd: kani::any(), message, wparam, lparam }), (message, wparam, lparam) == (0x0118, 0xFFFF, 0x8000_0118));
}

/// 全ての番号と引数で: 拒むのは登録の無い手続きの WM_TIMER と別のスレッドのウィンドウだけで、hwnd が 0 のメッセージは宛先を見ない。
#[kani::proof]
#[kani::unwind(1)]
fn user_dispatch_route() {
    let [hwnd, message, wparam, lparam]: [u32; 4] = kani::any();
    let registered: bool = kani::any();
    let which: u8 = kani::any();
    let timer = if registered { Registration::Registered } else { Registration::Unknown };
    let destination = match which % 3 {
        0 => Destination::Missing,
        1 => Destination::Own,
        _ => Destination::Foreign,
    };
    let answer = route(Posted { hwnd, message, wparam, lparam }, timer, destination);
    let proc_timer = message == WM_TIMER && lparam != 0;
    let blink = message == WM_SYSTIMER && wparam == BLINK_ID && lparam == BLINK_PROC;
    let sent = !proc_timer && !blink && hwnd != 0;
    assert_eq!(answer == Err(Refusal::TimerWithoutProc), proc_timer && !registered);
    assert_eq!(answer == Err(Refusal::OtherThreadWindow), sent && destination == Destination::Foreign);
    assert_eq!(answer == Ok(Route::Nothing), !proc_timer && !blink && hwnd == 0);
    assert_eq!(matches!(answer, Ok(Route::Deliver(_))), sent && destination == Destination::Own);
}
