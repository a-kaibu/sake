//! システムのコントロールの規則の証明: クラスのアトム、ダイアログの符号、作り方の様式、刻んだ線の大きさ、ボタンの状態と点。

use sake_geom::Size;

use super::button::{Marked, Press, point_inside, state_word};
use super::kind::{Kind, created_size};
use super::plan::plan;
use super::style::{ES_AUTOHSCROLL, WS_BORDER, WS_EX_CLIENTEDGE};
use super::{Hold, Mouse, Prepares, Surroundings, SystemClass};
use crate::look::Mark;
use crate::selection::Selection;
use crate::template::{ItemClass, Styles};

/// システムのクラスのアトムは互いに違い、ゲストのクラスの番号 (0xC000 から) と重ならない。
#[kani::proof]
#[kani::unwind(1)]
fn user_system_class_atoms_differ() {
    let all = [SystemClass::Dialog, SystemClass::Button, SystemClass::Edit, SystemClass::Static, SystemClass::ComboBox, SystemClass::ListBox, SystemClass::Progress, SystemClass::ScrollBar];
    let a: usize = kani::any();
    let b: usize = kani::any();
    kani::assume(a < all.len() && b < all.len() && a != b);
    let (Some(left), Some(right)) = (all[a].atom(), all[b].atom()) else { panic!("user32 のクラスにアトムが無い") };
    assert!(left < 0xC000);
    assert_ne!(left, right);
    assert!(SystemClass::RichEdit.atom().is_none() && SystemClass::RichEdit20A.atom().is_none() && SystemClass::RichEdit20W.atom().is_none());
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
    let Some(edit) = Kind::Edit { multiline, in_combo, selection: Selection::default() }.dialog_code() else { panic!("Edit の符号が無い") };
    assert_eq!(edit & 0x2000, 0);
    assert_eq!(edit & 0x0004 != 0, multiline);
    assert_eq!(Kind::TextStatic.dialog_code(), Some(0x0100));
    assert_eq!(Kind::Progress { low: 0, high: 100, pos: 0 }.dialog_code(), Some(0));
    assert_eq!(Kind::RichEdit { limit: 0x7FFF, whole: false }.dialog_code(), None);
}

/// マウスの受け方: 止めたコントロールは飛ばされ、使えるボタンは様式によらず受け、文字の Static は SS_NOTIFY が無いときだけ通す。
#[kani::proof]
#[kani::unwind(1)]
fn user_control_mouse() {
    let style: u32 = kani::any();
    let disabled = style & 0x0800_0000 != 0;
    let takes = if disabled { Mouse::Stopped } else { Mouse::Takes };
    assert_eq!(Kind::PushButton { default: kani::any() }.mouse(style), takes);
    let mark = if kani::any() { Mark::Tick } else { Mark::Dot };
    assert_eq!(Kind::CheckBox { automatic: kani::any(), checked: kani::any(), mark }.mouse(style), takes);
    let edit = Kind::Edit { multiline: false, in_combo: false, selection: Selection::default() }.mouse(style);
    let plain = style & 0xFFFF & !ES_AUTOHSCROLL == 0;
    assert_eq!(edit, if disabled { Mouse::Stopped } else if plain { Mouse::Takes } else { Mouse::Unmeasured });
    let text = Kind::TextStatic.mouse(style);
    assert_eq!(text, if disabled { Mouse::Stopped } else if style & 0x0100 != 0 { Mouse::Unmeasured } else { Mouse::Through });
    assert_eq!(Kind::FrameStatic.mouse(style), if disabled { Mouse::Stopped } else { Mouse::Unmeasured });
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
    match plan(&class, Styles { style, ex_style: 0 }, Surroundings { blank, comctl32: false, version6: false }) {
        Ok(made) => {
            assert_ne!(style & 0x4000_0000, 0);
            assert_eq!(made.style & 0x5800_0000, style & 0x5800_0000);
            assert_eq!(made.style & WS_BORDER, 0);
            assert_eq!(made.ex_style & WS_EX_CLIENTEDGE != 0, style & WS_BORDER != 0);
        }
        Err(_) => {}
    }
    assert!(plan(&class, Styles { style: style & !0x4000_0000, ex_style: 0 }, Surroundings { blank, comctl32: false, version6: false }).is_err());
}

/// 刻んだ線は細い向きが 2 で、長い向きが 2 減る。他の種類は大きさを変えない。
#[kani::proof]
#[kani::unwind(1)]
fn user_control_etched_size() {
    let cx: i32 = kani::any();
    let cy: i32 = kani::any();
    let size = Size { width: cx, height: cy };
    assert_eq!(created_size(&Kind::EtchedStatic { vertical: false }, size), Size { width: cx.saturating_sub(2), height: 2 });
    assert_eq!(created_size(&Kind::EtchedStatic { vertical: true }, size), Size { width: 2, height: cy.saturating_sub(2) });
    assert_eq!(created_size(&Kind::TextStatic, size), size);
}

/// 項目を作ると済む一度だけの準備: 棒は両方、Edit と RICHEDIT は WS_VSCROLL のときだけ SM_CXSIZE、他は無し。任意の様式。
#[kani::proof]
#[kani::unwind(1)]
fn user_control_prepares() {
    let style: u32 = kani::any();
    let scrolled = if style & 0x0020_0000 == 0 { Prepares::Nothing } else { Prepares::Size };
    assert_eq!(Kind::Progress { low: 0, high: 100, pos: 0 }.prepares(style), Prepares::SizeAndDialog);
    assert_eq!(Kind::Edit { multiline: kani::any(), in_combo: kani::any(), selection: Selection::default() }.prepares(style), scrolled);
    assert_eq!(Kind::RichEdit { limit: kani::any(), whole: kani::any() }.prepares(style), scrolled);
    assert_eq!(Kind::PushButton { default: kani::any() }.prepares(style), Prepares::Nothing);
    assert_eq!(Kind::TextStatic.prepares(style), Prepares::Nothing);
    assert_eq!(Kind::FrameStatic.prepares(style), Prepares::Nothing);
}

/// BM_GETSTATE の印は互いに重ならず、各々が自分の状態だけで決まる。
#[kani::proof]
#[kani::unwind(1)]
fn user_button_state() {
    let (checked, pressed, focus): (bool, bool, bool) = kani::any();
    let hold = match kani::any::<u8>() % 3 {
        0 => None,
        1 => Some(Hold::Mouse),
        _ => Some(Hold::Key),
    };
    let word = state_word(Marked { checked, focus }, Press { pressed, hold });
    assert_eq!((word & 0x01 != 0, word & 0x04 != 0, word & 0x08 != 0), (checked, pressed, focus));
    assert_eq!((word & 0x20 != 0, word & 0x40 != 0), (hold.is_some(), hold == Some(Hold::Mouse)));
    assert_eq!(word & !0x6D, 0);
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
    assert_eq!(point_inside(lparam, Size { width: size.0, height: size.1 }), inside);
}
