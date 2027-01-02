use proptest::prelude::*;

use super::*;

proptest! {
    #[test]
    fn every_case_of_a_message_has_one_route(
        hwnd in prop::sample::select(vec![0u32, 0x10]),
        message in prop::sample::select(vec![0x0200u32, WM_TIMER, WM_SYSTIMER, WM_PAINT, WM_DWMNCRENDERINGCHANGED]),
        wparam in prop::sample::select(vec![0u32, 1, BLINK_ID]),
        lparam in prop::sample::select(vec![0u32, 0x40_1000, BLINK_PROC]),
        registered: bool,
        destination in prop::sample::select(vec![Destination::Missing, Destination::Own, Destination::Foreign]),
    ) {
        let timer = if registered { Registration::Registered } else { Registration::Unknown };
        let posted = Posted { hwnd, message, wparam, lparam };
        let expected = match (message, wparam, lparam) {
            (WM_TIMER, _, 1..) if !registered => Err(Refusal::TimerWithoutProc),
            (WM_TIMER, _, proc_addr @ 1..) => Ok(Route::Timer { proc_addr }),
            (WM_SYSTIMER, BLINK_ID, BLINK_PROC) => Ok(Route::Blink),
            _ if hwnd == 0 => Ok(Route::Nothing),
            _ if destination == Destination::Missing => Ok(Route::Missing),
            _ if destination == Destination::Foreign => Err(Refusal::OtherThreadWindow),
            (WM_PAINT, _, _) => Ok(Route::Deliver(Delivery::Paint)),
            (WM_DWMNCRENDERINGCHANGED, 0, _) => Ok(Route::Deliver(Delivery::RenderingLost)),
            _ => Ok(Route::Deliver(Delivery::Plain)),
        };
        prop_assert_eq!(route(posted, timer, destination), expected);
    }
}
