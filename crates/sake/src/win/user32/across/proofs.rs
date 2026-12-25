//! 別のスレッドのウィンドウを見せる形 (`reveal_case`) の性質。送るメッセージと Windows 実機との照合は guest/otherwin.c の縦断試験。

use super::{Reveal, SWP_SHOW, reveal_case};
use crate::win::cases::User32Case;
use crate::win::user32::frame::{WS_CAPTION, WS_POPUP};
use crate::win::user32::family::WS_CHILD;
use crate::win::user32::place::{HWND_NOTOPMOST, Presence};

/// 測った形 (HWND_NOTOPMOST・0x43・題名の欄のあるメニューの無い重なるウィンドウ) だけを受け、隠れていて他のアプリが前面なら見せ、
/// 見えて前面なら知らせるだけ。
#[kani::proof]
#[kani::unwind(1)]
fn user_across_reveal() {
    let (after, flags, style, menu, alone): (u32, u32, u32, bool, bool) = kani::any();
    let presence = match kani::any::<u8>() % 3 {
        0 => Presence::Hidden,
        1 => Presence::Inactive,
        _ => Presence::Active,
    };
    let measured = style & WS_CAPTION == WS_CAPTION && style & WS_POPUP == 0 && style & WS_CHILD == 0 && !menu;
    let answer = reveal_case(after, flags, style, menu, presence, alone);
    if after != HWND_NOTOPMOST {
        assert_eq!(answer, Err(User32Case::OtherZOrder));
    } else if flags != SWP_SHOW {
        assert_eq!(answer, Err(User32Case::OtherSetWindowPosFlags));
    } else if !measured {
        assert_eq!(answer, Err(User32Case::AcrossOtherStyle));
    } else {
        match presence {
            Presence::Active => assert_eq!(answer, Ok(Reveal::Again)),
            Presence::Hidden if alone => assert_eq!(answer, Ok(Reveal::Shown)),
            Presence::Hidden | Presence::Inactive => assert_eq!(answer, Err(User32Case::AcrossOtherForeground)),
        }
    }
}
