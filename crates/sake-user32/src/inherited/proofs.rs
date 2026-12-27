//! 引き継いだウィンドウの元の手続きの、純粋な規則の証明。

use super::combo::choose;
use super::{application, measured_style};
use super::tab::{cut, inner, select};

/// 測った様式は WS_CHILD があり、見えず、クラスの様式がちょうど `own`。任意の様式。
#[kani::proof]
#[kani::unwind(1)]
fn user_derived_style() {
    let (style, combo): (u32, bool) = kani::any();
    let own = if combo { 0x0243 } else { 0 };
    let measured = style & 0xFFFF == own && style & 0x4000_0000 != 0 && style & 0xB9FE_0000 == 0;
    assert!(measured_style(style, own) == measured);
}

/// 選びは範囲の外へ出ず、断るときは変わらない。任意の数・選び・位置。
#[kani::proof]
#[kani::unwind(1)]
fn user_tab_select() {
    let (count, selected, index): (u32, u32, u32) = (kani::any(), kani::any(), kani::any());
    kani::assume(selected == u32::MAX || selected < count);
    let (answer, after) = select(count, selected, index);
    assert!(after == u32::MAX || after < count);
    assert!(if index < count || index == u32::MAX { answer == selected && after == index } else { answer == u32::MAX && after == selected });
}

/// 中身の長方形は、左右と下で 4、上でフォントの高さ + 行の他の高さだけ内側。任意の長方形と高さ。
#[kani::proof]
#[kani::unwind(1)]
fn user_tab_inner_rect() {
    let rect: [i32; 4] = kani::any();
    let (height, row): (i32, i32) = (kani::any(), kani::any());
    let [left, top, right, bottom] = inner(rect, height, row);
    assert!(left.wrapping_sub(rect[0]) == 4 && rect[2].wrapping_sub(right) == 4 && rect[3].wrapping_sub(bottom) == 4);
    assert!(top.wrapping_sub(rect[1]) == height.wrapping_add(row));
}

/// 書く文字は渡した場所を超えず、いつも 0 で終わり、前は元の文字の初めのまま。長さ 3 までの文字と任意の場所。
#[kani::proof]
#[kani::unwind(6)]
fn user_tab_text_fits() {
    let bytes: [u8; 3] = kani::any();
    let len: usize = kani::any();
    kani::assume(len <= bytes.len());
    let room: usize = kani::any();
    match cut(&bytes[..len], room) {
        None => assert!(room == 0),
        Some(out) => {
            assert!(out.len() <= room && out.len() <= len + 1);
            assert!(out[out.len() - 1] == 0 && out[..out.len() - 1] == bytes[..out.len() - 1]);
            assert!(out.len() == room || out.len() == len + 1);
        }
    }
}

/// 選びは範囲の外へ出ず、断るときは変わらない。任意の数・選び・位置。
#[kani::proof]
#[kani::unwind(1)]
fn user_combo_choose() {
    let (count, index): (u32, u32) = (kani::any(), kani::any());
    let selected: Option<u32> = kani::any();
    kani::assume(selected.is_none_or(|selected| selected < count));
    let (answer, after) = choose(count, selected, index);
    assert!(after.is_none_or(|after| after < count));
    assert!(if index < count { answer == index && after == Some(index) } else { answer == u32::MAX && after == selected });
}

/// アプリケーションの間の番号は、上の 2 ビットが 10 の 16 ビットの番号。任意の番号。
#[kani::proof]
#[kani::unwind(1)]
fn user_application_message() {
    let message: u32 = kani::any();
    assert!(application(message) == (message >> 14 == 2));
}
