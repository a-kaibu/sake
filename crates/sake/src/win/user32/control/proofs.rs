//! システムのコントロールの規則の証明: クラスのアトム、ダイアログの符号、作り方の様式、位置の収め方、刻んだ線の大きさ。

/// システムのクラスのアトムは互いに違い、ゲストのクラスの番号 (0xC000 から) と重ならない。
#[kani::proof]
#[kani::unwind(1)]
fn user_system_class_atoms_differ() {
    let all = [SystemClass::Dialog, SystemClass::Button, SystemClass::Edit, SystemClass::Static, SystemClass::ComboBox, SystemClass::Progress];
    let a: usize = kani::any();
    let b: usize = kani::any();
    kani::assume(a < all.len() && b < all.len() && a != b);
    let (Some(left), Some(right)) = (all[a].atom(), all[b].atom()) else { panic!("user32 のクラスにアトムが無い") };
    assert!(left < 0xC000);
    assert_ne!(left, right);
    assert!(SystemClass::RichEdit.atom().is_none() && SystemClass::RichEdit20A.atom().is_none());
}

/// ダイアログの符号: 押しボタンだけが DLGC_BUTTON を持ち、既定の押しボタンと他の押しボタンは別の印。
#[kani::proof]
#[kani::unwind(1)]
fn user_control_dialog_codes() {
    let default: bool = kani::any();
    let multiline: bool = kani::any();
    let in_combo: bool = kani::any();
    let Some(button) = Kind::PushButton { default }.dialog_code() else { panic!("押しボタンの符号が無い") };
    assert_eq!(button & 0x2000, 0x2000);
    assert_eq!(button & 0x0030, if default { 0x0010 } else { 0x0020 });
    let Some(edit) = Kind::Edit { multiline, in_combo }.dialog_code() else { panic!("Edit の符号が無い") };
    assert_eq!(edit & 0x2000, 0);
    assert_eq!(edit & 0x0004 != 0, multiline);
    assert_eq!(Kind::TextStatic.dialog_code(), Some(0x0100));
    assert_eq!(Kind::Progress { low: 0, high: 100, pos: 0 }.dialog_code(), Some(0));
    assert_eq!(Kind::RichEdit { limit: 0x7FFF }.dialog_code(), None);
}

/// BM_GETSTATE の印は互いに重ならず、各々が自分の状態だけで決まる。
#[kani::proof]
#[kani::unwind(1)]
fn user_button_state() {
    use super::super::seq::Hold;
    let (checked, pressed, focus): (bool, bool, bool) = kani::any();
    let hold = match kani::any::<u8>() % 3 {
        0 => None,
        1 => Some(Hold::Mouse),
        _ => Some(Hold::Key),
    };
    let word = super::button::state_word(checked, pressed, focus, hold);
    assert_eq!((word & 0x01 != 0, word & 0x04 != 0, word & 0x08 != 0), (checked, pressed, focus));
    assert_eq!((word & 0x20 != 0, word & 0x40 != 0), (hold.is_some(), hold == Some(Hold::Mouse)));
    assert_eq!(word & !0x6D, 0);
}

/// マウスの受け方: 止めたコントロールは断り、使えるボタンは様式によらず受け、文字の Static は SS_NOTIFY が無いときだけ通す。
#[kani::proof]
#[kani::unwind(1)]
fn user_control_mouse() {
    let style: u32 = kani::any();
    let disabled = style & 0x0800_0000 != 0;
    let takes = if disabled { super::Mouse::Unmeasured } else { super::Mouse::Takes };
    assert_eq!(Kind::PushButton { default: kani::any() }.mouse(style), takes);
    assert_eq!(Kind::CheckBox { automatic: kani::any(), checked: kani::any() }.mouse(style), takes);
    let text = Kind::TextStatic.mouse(style);
    assert_eq!(text, if disabled || style & 0x0100 != 0 { super::Mouse::Unmeasured } else { super::Mouse::Through });
    assert_eq!(Kind::FrameStatic.mouse(style), super::Mouse::Unmeasured);
}

/// 作り方は WS_CHILD の無い項目を断り、WS_CHILD と WS_VISIBLE と WS_DISABLED を残し、WS_BORDER を残さない。
#[kani::proof]
#[kani::unwind(2)]
fn user_control_plan_keeps_the_child_bits() {
    let style: u32 = kani::any();
    let which: u8 = kani::any();
    let class = match which % 3 {
        0 => ItemClass::Static,
        1 => ItemClass::Button,
        _ => ItemClass::Edit,
    };
    let blank: bool = kani::any();
    match plan(&class, style, 0, blank, false) {
        Ok(made) => {
            assert_ne!(style & 0x4000_0000, 0);
            assert_eq!(made.style & 0x5800_0000, style & 0x5800_0000);
            assert_eq!(made.style & super::WS_BORDER, 0);
            assert_eq!(made.ex_style & super::WS_EX_CLIENTEDGE != 0, style & super::WS_BORDER != 0);
        }
        Err(_) => {}
    }
    assert!(plan(&class, style & !0x4000_0000, 0, blank, false).is_err());
}

/// 収めた位置は範囲の中 (逆さの範囲は下端)。
#[kani::proof]
#[kani::unwind(1)]
fn user_progress_clamp_in_range() {
    let pos: i32 = kani::any();
    let low: i32 = kani::any();
    let high: i32 = kani::any();
    let got = clamp(pos, low, high);
    if low <= high {
        assert!(low <= got && got <= high);
        if low <= pos && pos <= high {
            assert_eq!(got, pos);
        }
    } else {
        assert!(got == low || got == pos);
    }
}

/// 刻んだ線は細い向きが 2 で、長い向きが 2 減る。他の種類は大きさを変えない。
#[kani::proof]
#[kani::unwind(1)]
fn user_control_etched_size() {
    let cx: i32 = kani::any();
    let cy: i32 = kani::any();
    assert_eq!(created_size(&Kind::EtchedStatic { vertical: false }, cx, cy), (cx.saturating_sub(2), 2));
    assert_eq!(created_size(&Kind::EtchedStatic { vertical: true }, cx, cy), (2, cy.saturating_sub(2)));
    assert_eq!(created_size(&Kind::TextStatic, cx, cy), (cx, cy));
}

/// 子を作ると済む一度だけの準備: 棒は両方、RICHEDIT は SM_CXSIZE、Edit は WS_VSCROLL のときだけ SM_CXSIZE、他は無し。任意の様式。
#[kani::proof]
#[kani::unwind(1)]
fn user_control_prepares() {
    let style: u32 = kani::any();
    let scrolled = if style & 0x0020_0000 != 0 { Prepares::Size } else { Prepares::Nothing };
    assert_eq!(Kind::Progress { low: 0, high: 100, pos: 0 }.prepares(style), Prepares::SizeAndDialog);
    assert_eq!(Kind::Edit { multiline: kani::any(), in_combo: kani::any() }.prepares(style), scrolled);
    assert_eq!(Kind::PushButton { default: kani::any() }.prepares(style), Prepares::Nothing);
    assert_eq!(Kind::TextStatic.prepares(style), Prepares::Nothing);
    assert_eq!(Kind::FrameStatic.prepares(style), Prepares::Nothing);
}

/// マウスの引数の点は、下位と上位の 16 ビットを符号つきの x と y として、大きさの中かを決める。任意の引数と大きさ。
#[kani::proof]
#[kani::unwind(1)]
fn user_button_point() {
    let (x, y): (i16, i16) = (kani::any(), kani::any());
    let size: (u32, u32) = (kani::any(), kani::any());
    let lparam = u32::from(y.cast_unsigned()) << 16 | u32::from(x.cast_unsigned());
    let (x, y) = (i64::from(x), i64::from(y));
    let inside = (0..i64::from(size.0)).contains(&x) && (0..i64::from(size.1)).contains(&y);
    assert_eq!(super::button::point_inside(lparam, size), inside);
}

use super::super::dialog::template::ItemClass;
use super::super::frame::dialog::Prepares;
use super::{Kind, SystemClass, clamp, created_size, plan};

/// どの高さのコンボボックスでも、描く三角はボタン (幅 17、高さは 4 低い) の縁の内に収まり、21 からは上下の余りの差が 1 以下。
#[kani::proof]
#[kani::unwind(1)]
fn user_combo_arrow() {
    let height: u32 = kani::any();
    let Some(arrow) = super::look::arrow_of(height) else {
        assert!(height < 21);
        return;
    };
    let button = i64::from(height) - 4;
    let (left, top) = arrow.at;
    let (right, below) = (17 - left - (arrow.rows * 2 - 1), button - top - arrow.rows);
    assert!(left >= 2 && top >= 2 && right >= 2 && below >= 2);
    if height >= 21 {
        assert!((below - top - 1).abs() <= 1 && below >= top - 1);
    }
}

/// 四辺を内へ同じだけ動かした矩形。幅と高さは 2 倍だけ縮む。
#[kani::proof]
#[kani::unwind(5)]
fn user_look_nested() {
    use crate::win::gdi32::surface::Area;
    let at: [i32; 4] = kani::any();
    let by: u16 = kani::any();
    let [left, top, right, bottom] = at.map(i64::from);
    let by = i64::from(by);
    let inner = super::look::nested(Area { left, top, right, bottom }, by);
    assert_eq!((inner.left - left, inner.top - top), (by, by));
    assert_eq!((inner.right - inner.left, inner.bottom - inner.top), (right - left - 2 * by, bottom - top - 2 * by));
}

/// 真ん中に置いた箱の、両側の余りの差は 1 以下。
#[kani::proof]
#[kani::unwind(1)]
fn user_control_face() {
    let (room, size): (i32, i32) = (kani::any(), kani::any());
    let (room, size) = (i64::from(room), i64::from(size));
    let before = super::look::middle(room, size);
    let after = room - size - before;
    assert!((after - before).abs() <= 1);
    assert!(room < size || before >= 0);
}

/// user32 が描くのに使う色の番号は、GetSysColor の表の中にあり、[`rgb`](crate::win::user32::syscolor::rgb) は表のその色。
#[kani::proof]
#[kani::unwind(1)]
fn user_colors_are_in_the_table() {
    use crate::win::user32::syscolor::{Color, SYSTEM_COLORS, rgb};
    let all = [Color::Window, Color::WindowFrame, Color::WindowText, Color::Face3d, Color::Shadow3d, Color::GrayText, Color::ButtonText, Color::Hilight3d, Color::DarkShadow3d, Color::Light3d];
    let at: usize = kani::any();
    kani::assume(at < all.len());
    let index = usize::from(all[at].index());
    assert!(index < SYSTEM_COLORS.len());
    let color = rgb(all[at]);
    assert_eq!(u32::from_le_bytes([color.red, color.green, color.blue, 0]), SYSTEM_COLORS[index] & 0x00FF_FFFF);
}
