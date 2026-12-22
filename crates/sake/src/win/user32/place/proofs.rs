//! ウィンドウの置き方と様式の書き換えの規則の証明。メッセージの列は guest/swphide.c と guest/fullwin.c などの縦断試験が見る。

use super::{Hiding, hide_case};
use crate::win::cases::User32Case;
use crate::win::user32::Rect;

/// 見えるウィンドウの MoveWindow は、活性の、題名の欄とメニューのあるポップアップを、描き直しを求めて、同じ長方形か広がる
/// 長方形へ動かす形だけを受ける。任意の様式と状態。
#[kani::proof]
#[kani::unwind(5)]
fn user_visible_move_case() {
    use crate::win::user32::place::{Presence, visible::{Target, VisibleMove, visible_move_case}};
    let style: u32 = kani::any();
    let [menu, repaint]: [bool; 2] = kani::any();
    let presence = match kani::any::<u8>() {
        0 => Presence::Hidden,
        1 => Presence::Inactive,
        _ => Presence::Active,
    };
    let target = match kani::any::<u8>() {
        0 => Target::Same,
        1 => Target::Grows,
        _ => Target::Other,
    };
    let measured = style & 0x00C0_0000 == 0x00C0_0000 && style & 0xC000_0000 == 0x8000_0000 && menu && presence == Presence::Active && repaint;
    match visible_move_case(style, menu, repaint, presence, target) {
        Ok(VisibleMove::Same) => assert!(measured && target == Target::Same),
        Ok(VisibleMove::Grown) => assert!(measured && target == Target::Grows),
        Err(_) => assert!(!measured || target == Target::Other),
    }
}

/// 広がるクライアントは、前のクライアントの画素を全て収め、左上が動き、新しい画素を持つ。画面の座標の任意の長方形。
#[kani::proof]
#[kani::unwind(5)]
fn user_client_grows() {
    let [a, b, c, d, e, f, g, h]: [i16; 8] = kani::any();
    let [old, new] = [[a, b, c, d], [e, f, g, h]].map(|[left, top, right, bottom]| {
        let [left, top, right, bottom] = [left, top, right, bottom].map(i32::from);
        kani::assume(left <= right && top <= bottom);
        Rect { left, top, right, bottom }
    });
    let sides = |rect: Rect| (rect.right - rect.left, rect.bottom - rect.top);
    let ((w, h), (wide, tall)) = (sides(old), sides(new));
    let expected = (old.left != new.left || old.top != new.top) && w <= wide && h <= tall && (w < wide || h < tall);
    assert_eq!(crate::win::user32::place::visible::client_grows(old, new), expected);
}

/// SetWindowLongA の GWL_STYLE は、同じ様式か、見えるメニューつきの重なるウィンドウの WS_POPUP だけの変化か、隠れたメニューつきのポップアップの
/// 枠を全て除く変化だけを受ける。題名の欄が無くなれば WS_EX_WINDOWEDGE だけが落ちる。任意の様式。
#[kani::proof]
#[kani::unwind(5)]
fn user_style_rewrite() {
    let [old, new]: [u32; 2] = kani::any();
    let [visible, menu]: [bool; 2] = kani::any();
    let bared = !visible && menu && old & 0xC0CB_0000 == 0x80CB_0000 && new == old - 0x00CB_0000;
    let popup = old ^ new == 0x8000_0000 && visible && menu && old & 0x00C0_0000 == 0x00C0_0000 && old & 0x4000_0000 == 0;
    assert_eq!(crate::win::user32::place::style::style_rewrite_case(old, new, visible, menu).is_ok(), old == new || popup || bared);
    let ex_style: u32 = kani::any();
    let kept = crate::win::user32::place::style::edge_kept(new, ex_style);
    assert_eq!(ex_style ^ kept, if new & 0x00C0_0000 == 0x00C0_0000 { 0 } else { ex_style & 0x100 });
}

/// SetWindowLongA の GWL_EXSTYLE は今と同じ値か WS_EX_TOPMOST だけを足す値を受け、拡張様式を変えない。任意の様式。
#[kani::proof]
#[kani::unwind(5)]
fn user_ex_style_rewrite() {
    let [old, value]: [u32; 2] = kani::any();
    match crate::win::user32::place::style::ex_style_rewrite(old, value) {
        Ok(new) => assert!(new == old && (value == old || (old ^ value == 8 && value & 8 == 8))),
        Err(_) => assert!(value != old && (old & 8 == 8 || value != old + 8)),
    }
}

/// 子の無いトップレベルだけを隠し、見えるものは前面でない活性のときだけ、隠れたものはいつでも受ける。
#[kani::proof]
#[kani::unwind(2)]
fn user_hide_case() {
    let lone_top: bool = kani::any();
    let visible: bool = kani::any();
    let active_behind: bool = kani::any();
    let got = hide_case(lone_top, visible, active_behind);
    if !lone_top || (visible && !active_behind) {
        assert!(got == Err(User32Case::HideUnmeasured));
    } else if visible {
        assert!(got == Ok(Hiding::Shown));
    } else {
        assert!(got == Ok(Hiding::Hidden));
    }
}

/// 重なるウィンドウの様式は WS_CLIPSIBLINGS だけが足され、子の様式はそのまま。二度書いても同じ。
#[kani::proof]
#[kani::unwind(1)]
fn user_kept_style() {
    use super::style::kept_style;
    let value: u32 = kani::any();
    let child: bool = kani::any();
    let kept = kept_style(value, child);
    assert_eq!(kept & !0x0400_0000, value & !0x0400_0000);
    assert_eq!(kept & 0x0400_0000 != 0, !child || value & 0x0400_0000 != 0);
    assert_eq!(kept_style(kept, child), kept);
}

/// 隠れたウィンドウを置く形は旗 0 と SWP_NOSIZE | SWP_SHOWWINDOW だけ。
#[kani::proof]
#[kani::unwind(1)]
fn user_hidden_shape() {
    use super::{HiddenPlace, hidden_shape};
    let flags: u32 = kani::any();
    let expected = if flags == 0 { Some(HiddenPlace::Activated) } else if flags == 0x41 { Some(HiddenPlace::Shown) } else { None };
    assert_eq!(hidden_shape(flags), expected);
}

/// クライアントの大きさが 0 の形だけを通す。任意の様式。
#[kani::proof]
#[kani::unwind(1)]
fn user_hidden_place_case() {
    let style: u32 = kani::any();
    let (visible, menu, empty): (bool, bool, bool) = kani::any();
    let got = super::hidden_place_case(visible, style, menu, empty);
    let overlapped = style & 0x00C0_0000 == 0x00C0_0000 && style & 0xC000_0000 == 0;
    let expected = if visible {
        Err(User32Case::PosFrameVisible)
    } else if !overlapped || menu {
        Err(User32Case::PosFrameOtherStyle)
    } else if !empty {
        Err(User32Case::PosFrameSizedClient)
    } else {
        Ok(())
    };
    assert_eq!(got, expected);
}
