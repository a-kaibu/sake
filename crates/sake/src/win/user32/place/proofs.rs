//! ウィンドウを置く規則 (隠れたウィンドウの動かし方の旗、活性にせずに見せる形、SWP_HIDEWINDOW の形) の、全ての様式と組についての性質。

use super::hide::{Hiding, hide_case};
use super::{Relocation, quiet_show_case, relocation};
use crate::win::cases::User32Case;
use crate::win::user32::Rect;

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

/// IsIconic: 様式の WS_MINIMIZE だけで決まる。
#[kani::proof]
#[kani::unwind(1)]
fn user_iconic_style() {
    let style: u32 = kani::any();
    assert_eq!(super::iconic_answer(style), (style >> 29) & 1);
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

/// 画面の外で準備する四つの形だけを、その旗と後ろの窓で通す。任意の二語。
#[kani::proof]
#[kani::unwind(1)]
fn user_offscreen_shape() {
    use super::offscreen::{Shape, shape};
    let (after, flags): (u32, u32) = kani::any();
    let expected = match (after, flags) {
        (0xFFFF_FFFE, 0x559) => Some(Shape::ShowAway),
        (0xFFFF_FFFE, 0x59B) => Some(Shape::HideAway),
        (0xFFFF_FFFE, 0x10A) => Some(Shape::Front),
        (0, 0x25) => Some(Shape::Settle),
        _ => None,
    };
    assert!(shape(after, flags) == expected);
}

/// 測った組だけを通す: 見せるのは隠れたもの、他は見えるもの、動かすのは活性のもの、隠すのは活性でないもの。
#[kani::proof]
#[kani::unwind(1)]
fn user_offscreen_stage() {
    use super::offscreen::{Activity, Shape, Sizing, Stage, measured};
    use crate::win::cases::User32Case;
    let shape = match kani::any::<u8>() % 4 { 0 => Shape::ShowAway, 1 => Shape::HideAway, 2 => Shape::Front, _ => Shape::Settle };
    let activity = match kani::any::<u8>() % 3 { 0 => Activity::Nobody, 1 => Activity::Active, _ => Activity::Other };
    let sizing = match kani::any::<u8>() % 3 { 0 => Sizing::Same, 1 => Sizing::Resized, _ => Sizing::Emptied };
    let (popup, visible, away): (bool, bool, bool) = kani::any();
    let got = measured(shape, Stage { popup, visible, away, sizing, activity });
    assert!((got == Err(User32Case::OffscreenOtherWindow)) == !popup);
    if got.is_ok() {
        assert!(away && sizing != Sizing::Emptied && activity != Activity::Other);
        assert!(sizing == Sizing::Same || (shape == Shape::Front && activity == Activity::Active));
        assert!(visible == (shape != Shape::ShowAway));
        assert!(activity == Activity::Nobody || shape == Shape::Front || shape == Shape::Settle);
        assert!(activity == Activity::Active || shape != Shape::Settle);
    } else if popup && away && sizing == Sizing::Same && activity == Activity::Nobody {
        assert!(shape == Shape::Settle || visible == (shape == Shape::ShowAway));
    } else if popup && away && visible && activity == Activity::Active && shape == Shape::Front {
        assert!(sizing == Sizing::Emptied);
    }
}

/// 同じ大きさは同じ、枠より大きい別の大きさは変える、枠の中に収まる大きさと負の大きさはクライアントが残らない。
/// 任意の枠・クライアント・渡した大きさ (ウィンドウの幅と高さは座標の差なので 2^31 より小さい)。
#[kani::proof]
#[kani::unwind(1)]
fn user_offscreen_sizing() {
    use super::offscreen::{Sizing, sizing};
    let [width, height, inner_width, inner_height]: [u32; 4] = kani::any();
    let (cx, cy): (i32, i32) = kani::any();
    kani::assume(width < 1 << 31 && height < 1 << 31 && inner_width <= width && inner_height <= height);
    let (left_over, top_over) = (i64::from(cx) - i64::from(width - inner_width), i64::from(cy) - i64::from(height - inner_height));
    let expected = if i64::from(cx) == i64::from(width) && i64::from(cy) == i64::from(height) {
        Sizing::Same
    } else if left_over > 0 && top_over > 0 {
        Sizing::Resized
    } else {
        Sizing::Emptied
    };
    assert!(sizing((width, height), (inner_width, inner_height), (cx, cy)) == expected);
}

/// ずらした長方形は幅も高さも同じで、逆にずらせば元に戻る。任意の座標とずれ。
#[kani::proof]
#[kani::unwind(1)]
fn user_offscreen_shift() {
    use crate::win::user32::Rect;
    let [left, top, right, bottom, dx, dy]: [i32; 6] = kani::any();
    let rect = Rect { left, top, right, bottom };
    let moved = super::offscreen::shifted(rect, dx, dy);
    assert!(moved.left == left.wrapping_add(dx) && moved.top == top.wrapping_add(dy));
    assert!(moved.right.wrapping_sub(moved.left) == right.wrapping_sub(left) && moved.bottom.wrapping_sub(moved.top) == bottom.wrapping_sub(top));
    assert!(super::offscreen::shifted(moved, dx.wrapping_neg(), dy.wrapping_neg()) == rect);
}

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

/// SetWindowLongA の GWL_STYLE は、同じ様式か、見えるメニューつきの題名のあるウィンドウの WS_POPUP だけの変化をビットの変化とし、
/// メニューも子も無い見える題名のあるウィンドウの WS_VISIBLE だけの変化を隠すとする。隠れたメニューつきのポップアップの
/// 枠を全て除く変化もビットの変化。他は拒む。題名の欄が無くなれば WS_EX_WINDOWEDGE だけが落ちる。任意の様式。
#[kani::proof]
#[kani::unwind(5)]
fn user_style_rewrite() {
    let [old, new]: [u32; 2] = kani::any();
    let [visible, menu, children]: [bool; 3] = kani::any();
    use crate::win::user32::place::style::{StyleRewrite, style_rewrite_case};
    let titled = visible && old & 0x00C0_0000 == 0x00C0_0000 && old & 0x4000_0000 == 0;
    let bared = !visible && menu && old & 0xC0CB_0000 == 0x80CB_0000 && new == old - 0x00CB_0000;
    let expected = if old == new || (old ^ new == 0x8000_0000 && titled && menu) || bared {
        Ok(StyleRewrite::Bits)
    } else if old ^ new == 0x1000_0000 && titled && !menu && !children {
        Ok(StyleRewrite::Hide)
    } else {
        Err(User32Case::ChangeStyle)
    };
    assert_eq!(style_rewrite_case(old, new, visible, menu, children), expected);
    let ex_style: u32 = kani::any();
    let kept = crate::win::user32::place::style::edge_kept(new, ex_style);
    assert_eq!(ex_style ^ kept, if new & 0x00C0_0000 == 0x00C0_0000 { 0 } else { ex_style & 0x100 });
}

/// SetWindowLongA の GWL_EXSTYLE は、WS_EX_ACCEPTFILES (0x10) と WS_EX_WINDOWEDGE (0x100、外す向きだけ) だけの変化か、WS_EX_TOPMOST (8) だけを
/// 足す値を受ける。ウィンドウの拡張様式で変わるのは WS_EX_ACCEPTFILES だけで、知らせる値は足せない WS_EX_TOPMOST の他は渡した値。任意の様式。
#[kani::proof]
#[kani::unwind(5)]
fn user_ex_style_rewrite() {
    let [old, value]: [u32; 2] = kani::any();
    let topmost = value ^ old == 8 && old & 8 == 0;
    let written = (old ^ value) & !0x110 == 0 && (old & 0x100 != 0 || value & 0x100 == 0);
    match crate::win::user32::place::style::ex_style_rewrite(old, value) {
        Ok(styles) => {
            assert!(topmost || written);
            assert_eq!(styles.stored & !0x10, old & !0x10);
            assert_eq!(styles.stored & 0x10, value & 0x10);
            assert_eq!(styles.told, if topmost { old } else { value });
        }
        Err(_) => assert!(!topmost && !written),
    }
}

/// 同じ大きさは変えず、クラスの様式が両方の向きの描き直しなら全体を描き直し、どちらも無ければ伸びない大きさだけを変える。
#[kani::proof]
#[kani::unwind(1)]
fn user_fit_size() {
    use super::fit::{Fit, fit};
    let (class, old, new): (u32, (u32, u32), (u32, u32)) = kani::any();
    let grown = new.0 > old.0 || new.1 > old.1;
    match fit(class, old, new) {
        Ok(Fit::Same) => assert_eq!(old, new),
        Ok(Fit::Whole) => assert!(old != new && class & 3 == 3),
        Ok(Fit::Shrunk) => assert!(old != new && class & 3 == 0 && !grown),
        Err(User32Case::FitGrown) => assert!(class & 3 == 0 && grown),
        Err(User32Case::FitOtherStyle) => assert!(old != new && matches!(class & 3, 1 | 2)),
        Err(_) => unreachable!(),
    }
}

/// 隠れたウィンドウは左上と大きさの両方を変えるときだけ見せ、見えるウィンドウは同じ長方形だけを通す。任意の長方形。
#[kani::proof]
#[kani::unwind(1)]
fn user_reveal_shape() {
    use super::reveal::{Reveal, reveal_shape};
    let [left, top, right, bottom, x, y, w, h]: [i32; 8] = kani::any();
    let from = Rect { left, top, right, bottom };
    let to = Rect { left: x, top: y, right: x.wrapping_add(w), bottom: y.wrapping_add(h) };
    let visible: bool = kani::any();
    let moved = (left, top) != (x, y);
    let sized = (right.wrapping_sub(left), bottom.wrapping_sub(top)) != (w, h);
    match reveal_shape(visible, from, to) {
        Ok(Reveal::Same) => assert!(visible && from == to),
        Ok(Reveal::Shown) => assert!(!visible && moved && sized),
        Err(User32Case::RevealMovesVisible) => assert!(visible && (moved || sized)),
        Err(User32Case::RevealInPlace) => assert!(!visible && !(moved && sized)),
        Err(_) => unreachable!(),
    }
}

/// 手続きの書き換え: 足せる旗は SWP_NOMOVE と SWP_NOSIZE だけで、渡した旗は消せない。任意の旗の組。
#[kani::proof]
#[kani::unwind(1)]
fn user_kept_by_procedure() {
    let (sent, asked): (u32, u32) = kani::any();
    let added = sent ^ asked;
    match super::asked::kept_by_procedure(sent, asked) {
        Some(kept) => {
            assert!(added & !3 == 0 && asked & sent == sent);
            assert_eq!((kept.origin, kept.size), (asked & 2 != 0, asked & 1 != 0));
        }
        None => assert!(added & !3 != 0 || sent & !asked != 0),
    }
}

/// 隠れた、題名の欄のあるメニューの無い重なるウィンドウだけを通す。任意の様式。
#[kani::proof]
#[kani::unwind(1)]
fn user_hidden_place_case() {
    let style: u32 = kani::any();
    let (visible, menu): (bool, bool) = kani::any();
    let got = super::framed::hidden_place_case(visible, style, menu);
    let overlapped = style & 0x00C0_0000 == 0x00C0_0000 && style & 0xC000_0000 == 0;
    let expected = if visible {
        Err(User32Case::PosFrameVisible)
    } else if !overlapped || menu {
        Err(User32Case::PosFrameOtherStyle)
    } else {
        Ok(())
    };
    assert_eq!(got, expected);
}

/// 隠れたウィンドウを置く旗: 替わらない位置と大きさの旗だけを足し、WM_NCCALCSIZE はクライアントの旗の両方を足す。
#[kani::proof]
#[kani::unwind(1)]
fn user_framed_flags() {
    let (moved, sized): (bool, bool) = (kani::any(), kani::any());
    let super::framed::FramedFlags { calc, placed } = super::framed::framed_flags(moved, sized);
    assert_eq!(placed & 2, if moved { 0 } else { 2 });
    assert_eq!(placed & 1, if sized { 0 } else { 1 });
    assert_eq!(placed & !3, 0x002C);
    assert_eq!(calc, placed | 0x1800);
}

/// ウィンドウの動かし方の旗 (隠れていれば 0x1C、見えていれば 0x14 に足す): 変わらない位置と大きさに SWP_NOMOVE・SWP_NOSIZE とクライアントの印を足し、大きさが変わる
/// ときだけ WM_NCCALCSIZE を送る。全ての組。
#[kani::proof]
#[kani::unwind(1)]
fn user_relocation() {
    let (moved, sized, visible): (bool, bool, bool) = (kani::any(), kani::any(), kani::any());
    let keep = |kept: bool, bits: u32| if kept { bits } else { 0 };
    let base = if visible { 0x14 } else { 0x1C };
    let expected = base | keep(!sized, 0x0801) | keep(!moved, 2);
    match relocation(base, moved, sized) {
        Relocation::Same => assert!(!moved && !sized),
        Relocation::Moved { placed } => assert!(moved && !sized && placed == expected),
        Relocation::Sized { calc, placed } => assert!(sized && placed == expected && calc == placed | 0x1800),
    }
}

/// 活性にせずに見せる測った形: 題名の欄・システムメニュー・最小化のボタンのある、メニューも大きさも無いポップアップで、他に
/// 見えるウィンドウが無い。任意の様式。
#[kani::proof]
#[kani::unwind(1)]
fn user_quiet_show_case() {
    let style: u32 = kani::any();
    let (menu, empty, alone): (bool, bool, bool) = (kani::any(), kani::any(), kani::any());
    let result = quiet_show_case(style, menu, empty, alone);
    let popup = style & !0x1200_0000 == 0x84CA_0000;
    assert_eq!(result.is_ok(), popup && !menu && empty && alone);
    if !popup || menu {
        assert_eq!(result, Err(User32Case::QuietShowOtherStyle));
    }
}

/// SetWindowPos の SWP_NOZORDER の測った形: 見えて活性の、題名の欄がありメニューの無いポップアップで、長方形を変えるなら
/// クライアントの大きさが 0、同じ長方形ならクライアントの大きさが 0 でない形だけを通す。任意の様式。
#[kani::proof]
#[kani::unwind(1)]
fn user_shown_move_case() {
    let style: u32 = kani::any();
    let visible: bool = kani::any();
    let menu: bool = kani::any();
    let empty: bool = kani::any();
    let active: bool = kani::any();
    let unchanged: bool = kani::any();
    let presence = match (visible, active) {
        (false, _) => crate::win::user32::place::Presence::Hidden,
        (true, false) => crate::win::user32::place::Presence::Inactive,
        (true, true) => crate::win::user32::place::Presence::Active,
    };
    let got = crate::win::user32::place::shown_move_case(presence, style, menu, empty, unchanged);
    let popup = style & 0x00C0_0000 == 0x00C0_0000 && style & 0xC000_0000 == 0x8000_0000 && !menu;
    let expected = if !visible {
        Err(User32Case::PosMoveHidden)
    } else if !popup {
        Err(User32Case::PosMoveOtherStyle)
    } else if !unchanged && !empty {
        Err(User32Case::PosMoveDrawnClient)
    } else if unchanged && empty {
        Err(User32Case::PosSameEmptyClient)
    } else if !active {
        Err(User32Case::PosMoveInactive)
    } else if unchanged {
        Ok(crate::win::user32::place::ShownMove::Same)
    } else {
        Ok(crate::win::user32::place::ShownMove::Placed)
    };
    assert_eq!(got, expected);
}
