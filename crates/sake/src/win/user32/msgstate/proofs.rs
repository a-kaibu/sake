//! 列の状態の語の、任意の印についての性質。

use crate::win::user32::Point;
use crate::win::user32::message::TickCount;
use crate::win::user32::queue::Last;
use crate::win::user32::retrieve::{DOUBLE_CLICK_TIME, within_double_click};

use super::status;

/// 任意の種類と印: 知らない種類があるときだけ断り、他は上位の語が列にあるもの、下位の語が新しいもので、尋ねない種類は出ない。
#[kani::proof]
#[kani::unwind(1)]
fn user_queue_status_flags() {
    let (flags, waiting, fresh): (u32, u32, u32) = kani::any();
    match status(flags, waiting, fresh) {
        None => assert!(flags & 0xFFFF_A200 != 0),
        Some(word) => {
            assert!(flags & 0xFFFF_A200 == 0);
            assert_eq!(word >> 16, waiting & flags);
            assert_eq!(word % 0x1_0000, fresh & flags);
        }
    }
}

/// 任意の位置と語: 位置は横が下位、縦が上位の語で、追加の語を替えても時刻と位置は変わらず、前の語が返る。
#[kani::proof]
#[kani::unwind(1)]
fn user_message_extra() {
    let (x, y): (i32, i32) = kani::any();
    let (time, extra, put): (u32, u32, u32) = kani::any();
    let mut last = Last::taken(TickCount::from_guest(time), Point { x, y }, extra);
    let pos = last.pos;
    assert_eq!(pos as u16, x as u16);
    assert_eq!((pos >> 16) as u16, y as u16);
    assert_eq!(last.put_extra(put), extra);
    assert_eq!(last, Last { time, pos, extra: put });
}

/// 任意の時刻: 二度押しと数えるのは、最初の押しから 500 ミリ秒までだけ (時刻が回っても同じ)。
#[kani::proof]
#[kani::unwind(1)]
fn user_double_click_time() {
    let (first, after): (u32, u32) = kani::any();
    assert_eq!(DOUBLE_CLICK_TIME, 500);
    assert_eq!(within_double_click(first, first.wrapping_add(after)), after < 501);
}
