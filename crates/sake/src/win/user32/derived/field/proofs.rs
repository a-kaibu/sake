//! 入力欄の状態と、書式の長方形と、状態だけで決まる答えの Kani の検証。

use super::super::Creation;
use super::{Derived, EM_GETLIMITTEXT, EM_GETMARGINS, EM_GETMODIFY, EM_GETPASSWORDCHAR, EM_GETSEL, EM_LIMITTEXT, EM_SETMARGINS, EM_SETMODIFY, EM_SETSEL, Field, WM_GETDLGCODE, WM_GETFONT, WM_KEYUP, answer, changed, created, format, scrolled};

pub(super) fn any() -> Field {
    Field {
        font: kani::any(),
        limit: kani::any(),
        margins: kani::any(),
        selected: kani::any(),
        from: kani::any(),
        many: kani::any(),
        sent: kani::any(),
        modified: kani::any(),
        active: kani::any(),
        lit: kani::any(),
        stale: kani::any(),
    }
}

/// 覚えた値を尋ねるメッセージに、`answer` が `field` の値を答える。
pub(super) fn remembered<A: Fn(u32) -> Option<u32>>(field: Field, answer: A) {
    assert_eq!(answer(EM_GETLIMITTEXT), Some(field.limit));
    assert_eq!(answer(EM_GETMODIFY), Some(u32::from(field.modified)));
    assert_eq!(answer(EM_GETMARGINS), Some(field.margins));
    assert_eq!(answer(WM_GETFONT), Some(field.font));
}

#[kani::proof]
#[kani::unwind(1)]
fn user_field_changes() {
    let field = any();
    assert_eq!((field.font(), field.margins(), field.many(), field.selected(), field.active(), field.stale()), (field.font, field.margins, field.many, field.selected, field.active, field.stale));
    assert_eq!(field.marks(), field.from != field.selected);
    let font: u32 = kani::any();
    assert_eq!(field.dress(font), Field { font, margins: if field.many { 0x0001_0003 } else { 0x0001_0001 }, ..field });
    let gained: bool = kani::any();
    let moved = field.focus(gained);
    assert_eq!(moved, Field { active: gained, stale: true, ..field });
    let (drawn, pictures) = moved.light();
    assert_eq!(drawn, Field { lit: gained, stale: false, ..moved });
    assert_eq!(pictures, if field.lit == gained || field.many { 1 } else { 2 });
    let caret: bool = kani::any();
    assert_eq!(field.denied(caret), !field.many && !field.active && !caret);
    let sent: u16 = kani::any();
    assert_eq!(field.send(sent), Field { sent, ..field });
    assert_eq!(field.sent(), field.sent);
}

#[kani::proof]
#[kani::unwind(1)]
fn user_field_created() {
    let creation = Creation { style: kani::any(), ex_style: kani::any(), title: kani::any() };
    match created(creation) {
        Some(Derived::Edit(field)) => {
            assert_eq!((creation.style, creation.ex_style), (if field.many { 0x4431_08C4 } else { 0x4401_00C0 }, 0x200));
            assert_eq!((field.font, field.limit, field.margins, field.selected, field.from), (0, 30000, 0, 0, 0));
            assert!(!field.modified && !field.active && !field.lit && !field.stale && field.sent == 0);
        }
        Some(_) => unreachable!(),
        None => assert!(!matches!((creation.style, creation.ex_style), (0x4401_00C0 | 0x4431_08C4, 0x200))),
    }
}

#[kani::proof]
#[kani::unwind(17)]
fn user_field_format() {
    let (width, height, cell): (i32, i32, i32) = (kani::any(), kani::any(), kani::any());
    let margins: u32 = kani::any();
    if let Some([left, top, right, bottom]) = format((width, height), margins, cell) {
        assert!(1 <= left && left < right && right < width);
        assert!(0 <= top && top < bottom && bottom <= height);
        assert_eq!(left, 1 + (margins & 0xFFFF).cast_signed());
        assert_eq!(width - right, 1 + (margins >> 16).cast_signed());
        assert_eq!(bottom - top, cell.min(height));
        assert_eq!(top == 1, i64::from(cell) + 2 <= i64::from(height));
    }
    assert_eq!(format((0x17F, 0x10), 0, 18), Some([1, 0, 0x17E, 0x10]));
    assert_eq!(format((0x17F, 0x10), 0x0001_0001, 12), Some([2, 1, 0x17D, 13]));
    assert_eq!(format((0x17F, 0x10), 0, 12), Some([1, 1, 0x17E, 13]));
}

#[kani::proof]
#[kani::unwind(1)]
fn user_field_scroll() {
    let (end, right): (i32, i32) = (kani::any(), kani::any());
    match scrolled(end, right) {
        Some((sent, caret)) => {
            assert!(end >= 0 && right > 0 && caret >= 0 && caret < right);
            assert_eq!(sent == 0, end <= right);
            assert!(sent == 0 || end - i32::from(sent) == right);
            assert!(caret == end - i32::from(sent) || (caret == right - 1 && end >= right));
        }
        None => assert!(end < 0 || right <= 0 || i64::from(end) - i64::from(right) > 0xFFFF),
    }
}

#[kani::proof]
#[kani::unwind(1)]
fn user_field_settings() {
    let field = any();
    let letters: u16 = kani::any();
    let (message, wparam, lparam): (u32, u32, u32) = (kani::any(), kani::any(), kani::any());
    match changed(field, letters, message, wparam, lparam) {
        Some((after, value)) => {
            let (want, answer) = match message {
                EM_SETMARGINS => (Field { margins: lparam, ..field }, 0),
                EM_LIMITTEXT => (Field { limit: 0x7FFF_FFFE, ..field }, 1),
                EM_SETMODIFY => (Field { modified: wparam != 0, ..field }, 1),
                EM_SETSEL => (Field { selected: letters, ..field }, 1),
                _ => unreachable!(),
            };
            assert_eq!((after, value), (want, answer));
        }
        None => assert!(!(message == EM_SETMODIFY && lparam == 0)),
    }
    if field.active {
        assert_eq!(changed(field, letters, EM_SETSEL, wparam, lparam), None);
    }
}

#[kani::proof]
#[kani::unwind(1)]
fn user_field_answers() {
    let field = any();
    assert_eq!(answer(field, EM_GETSEL, 0, 0), Some(u32::from(field.selected) << 16));
    remembered(field, |message| answer(field, message, 0, 0));
    assert_eq!(answer(field, WM_GETDLGCODE, 0, 0), Some(0x89));
    assert_eq!(answer(field, EM_GETPASSWORDCHAR, 0, 0), Some(0));
    assert_eq!(answer(field, WM_KEYUP, 13, kani::any()), Some(0));
    let message: u32 = kani::any();
    if !matches!(message, EM_GETSEL | EM_GETLIMITTEXT | EM_GETMODIFY | EM_GETMARGINS | WM_GETFONT | WM_GETDLGCODE | EM_GETPASSWORDCHAR | WM_KEYUP) {
        assert_eq!(answer(field, message, kani::any(), kani::any()), None);
    }
}
