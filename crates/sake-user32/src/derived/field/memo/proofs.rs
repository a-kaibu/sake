//! 複数行の入力欄の書式の長方形・選び・答え・当たりの Kani の検証。

use super::super::super::super::{Point, Rect};
use super::super::proofs::{any, remembered};
use super::{EM_GETFIRSTVISIBLELINE, EM_GETLIMITTEXT, EM_GETMARGINS, EM_GETMODIFY, EM_GETPASSWORDCHAR, EM_GETSEL, WM_DESTROY, WM_GETDLGCODE, WM_GETFONT, WM_KEYUP, WM_MOVE, WM_NCDESTROY, WM_SHOWWINDOW, WM_UAHDESTROYWINDOW, answer, chosen, format, hit};

#[kani::proof]
#[kani::unwind(17)]
fn user_memo_format() {
    let (width, height): (i32, i32) = (kani::any(), kani::any());
    let margins: u32 = kani::any();
    if let Some([left, top, right, bottom]) = format((width, height), margins) {
        assert!(1 <= left && left < right && right < width);
        assert_eq!((top, bottom), (1, height - 1));
        assert!(top < bottom);
        assert_eq!(left, 1 + (margins & 0xFFFF).cast_signed());
        assert_eq!(width - right, 1 + (margins >> 16).cast_signed());
    } else {
        let room = i64::from(width) - 2 - i64::from(margins & 0xFFFF) - i64::from(margins >> 16);
        assert!(room <= 0 || height <= 2);
    }
    assert_eq!(format((466, 156), 0x0001_0003), Some([4, 1, 464, 155]));
}

#[kani::proof]
#[kani::unwind(1)]
fn user_memo_selects() {
    let letters: u16 = kani::any();
    let (wparam, lparam): (u32, u32) = (kani::any(), kani::any());
    let whole = wparam == 0 && lparam == u32::MAX;
    match chosen(letters, wparam, lparam) {
        Some((from, to)) if whole => assert_eq!((from, to), (0, letters)),
        Some((from, to)) => assert!(from == to && u32::from(from) == wparam && wparam == lparam && to <= letters),
        None => assert!(!whole && (wparam != lparam || wparam > u32::from(letters))),
    }
}

#[kani::proof]
#[kani::unwind(1)]
fn user_memo_answers() {
    let field = any();
    assert_eq!(answer(field, EM_GETSEL, 0, 0), Some(u32::from(field.from) | u32::from(field.selected) << 16));
    remembered(field, |message| answer(field, message, 0, 0));
    assert_eq!(answer(field, WM_GETDLGCODE, 0, 0), Some(0x8D));
    assert_eq!(answer(field, WM_DESTROY, 0, 0), Some(1));
    let (message, wparam, lparam): (u32, u32, u32) = (kani::any(), kani::any(), kani::any());
    let quiet = match message {
        EM_GETPASSWORDCHAR | EM_GETFIRSTVISIBLELINE | WM_UAHDESTROYWINDOW | WM_NCDESTROY => wparam == 0 && lparam == 0,
        WM_KEYUP => wparam == 13,
        WM_MOVE | WM_SHOWWINDOW => true,
        _ => false,
    };
    if quiet {
        assert_eq!(answer(field, message, wparam, lparam), Some(0));
    } else if !matches!(message, EM_GETSEL | EM_GETLIMITTEXT | EM_GETMODIFY | EM_GETMARGINS | WM_GETFONT | WM_GETDLGCODE | WM_DESTROY) {
        assert_eq!(answer(field, message, wparam, lparam), None);
    }
}

#[kani::proof]
#[kani::unwind(1)]
fn user_memo_hit() {
    let client = Rect { left: kani::any(), top: kani::any(), right: kani::any(), bottom: kani::any() };
    kani::assume(client.left <= client.right && client.top <= client.bottom);
    kani::assume(client.right <= i32::MAX - 17 && client.bottom <= i32::MAX - 17);
    let point = Point { x: kani::any(), y: kani::any() };
    let across = client.left <= point.x && point.x < client.right;
    let down = client.top <= point.y && point.y < client.bottom;
    let right = client.right <= point.x && point.x < client.right + 17;
    let below = client.bottom <= point.y && point.y < client.bottom + 17;
    let want = if across && down {
        Some(1)
    } else if right && down {
        Some(7)
    } else if right && below {
        Some(4)
    } else {
        None
    };
    assert_eq!(hit(point, client), want);
}
