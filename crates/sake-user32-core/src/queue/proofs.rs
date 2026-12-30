//! 列の値の性質。

use sake_geom::Point;

use super::calls::in_send_ex;
use super::{Last, SenderKind};
use crate::message::TickCount;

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

/// InSendMessageEx: 送り手が無ければ 0、SendNotifyMessageA なら 2、答えを待つ送り手なら 1 で、先に答えた後は 9 (その送り手が終わっていれば 10)。
#[kani::proof]
#[kani::unwind(1)]
fn user_in_send_ex() {
    let replied: bool = kani::any();
    assert_eq!(in_send_ex(None), 0);
    assert_eq!(in_send_ex(Some((SenderKind::Notify, replied))), 2);
    assert_eq!(in_send_ex(Some((SenderKind::Waiting, replied))), if replied { 9 } else { 1 });
    assert_eq!(in_send_ex(Some((SenderKind::Exited, replied))), if replied { 10 } else { 1 });
}
