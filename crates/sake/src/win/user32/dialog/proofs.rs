//! ダイアログの規則の証明: 単位から画素、真ん中の置き方、手続きの答えをそのまま返すメッセージ。テンプレートの名前の読み方は template/proofs.rs。

use super::{centered, direct_result, shell_face, to_pixels};
use crate::win::kernel32::muldiv::mul_div;
use crate::run::CodePage;
use crate::win::cases::User32Case;

/// 単位から画素へは、横の二つを横の単位、縦の二つを縦の単位で別々に MulDiv する。
#[kani::proof]
#[kani::unwind(5)]
fn user_dialog_units_to_pixels() {
    let units: [i32; 4] = [i32::from(kani::any::<i16>()), i32::from(kani::any::<i16>()), i32::from(kani::any::<i16>()), i32::from(kani::any::<i16>())];
    let across = i32::from(kani::any::<u8>());
    let down = i32::from(kani::any::<u8>());
    let got = to_pixels(units, (across, down));
    for side in 0..4 {
        let (scale, base) = if side % 2 == 0 { (across, 4) } else { (down, 8) };
        assert_eq!(got[side], mul_div(units[side], scale, base));
    }
}

/// 真ん中に置いた箱の左右の余りの差は 0 か 1。
#[kani::proof]
#[kani::unwind(1)]
fn user_dialog_centered() {
    let low = i32::from(kani::any::<i16>());
    let width = i32::from(kani::any::<u16>());
    let size = i32::from(kani::any::<u16>());
    kani::assume(size <= width);
    let high = low + width;
    let Some(left) = centered(low, high, size) else { panic!("収まる箱の左端は 32 ビットに収まる") };
    let before = left - low;
    let after = high - (left + size);
    assert!(after - before == 0 || after - before == 1);
}

/// 手続きの答えをそのまま返すのは WM_CTLCOLOR* と五つのメッセージだけ。
#[kani::proof]
#[kani::unwind(1)]
fn user_dialog_direct_results() {
    let message: u32 = kani::any();
    let colour = 0x0132 <= message && message <= 0x0138;
    let named = message == 0x0039 || message == 0x002E || message == 0x002F || message == 0x0037 || message == 0x0110;
    let expected = colour || named;
    assert_eq!(direct_result(message), expected);
}

/// GetDlgItem の子: 並びの順で最初の、親と番号の当たる子。他の親の子と親の無いウィンドウは当たらない。
#[kani::proof]
#[kani::unwind(4)]
fn user_dialog_item_lookup() {
    use super::super::{Family, Hwnd};
    let parent = Hwnd(kani::any());
    let id: u32 = kani::any();
    let families = [
        if kani::any() { Family::Top } else { Family::Child { parent: Hwnd(kani::any()), id: kani::any() } },
        if kani::any() { Family::Top } else { Family::Child { parent: Hwnd(kani::any()), id: kani::any() } },
        if kani::any() { Family::Top } else { Family::Child { parent: Hwnd(kani::any()), id: kani::any() } },
    ];
    let children = [(Hwnd(1), families[0]), (Hwnd(2), families[1]), (Hwnd(3), families[2])];
    let wanted = Family::Child { parent, id };
    let expected = if families[0] == wanted { Some(Hwnd(1)) } else if families[1] == wanted { Some(Hwnd(2)) } else if families[2] == wanted { Some(Hwnd(3)) } else { None };
    assert_eq!(super::first_item(&children, parent, id), expected);
}

/// EndDialog の値: 最後に覚えた値が答えになり、他の欄は変えない。系の基準の単位は横 8、縦 16。
#[kani::proof]
#[kani::unwind(1)]
fn user_dialog_end_value() {
    let modal = super::Modal { font: kani::any(), units: (kani::any(), kani::any()), def_id: kani::any(), focus: None, ended: None, param: kani::any(), owner: kani::any::<bool>().then(|| crate::win::user32::Hwnd(kani::any())) };
    let first: u32 = kani::any();
    let last: u32 = kani::any();
    let got = modal.ended_with(first).ended_with(last);
    assert_eq!(got.ended, Some(last));
    assert_eq!(super::Modal { ended: None, ..got }, modal);
    assert_eq!(super::SYSTEM_BASE_UNITS & 0xFFFF, 8);
    assert_eq!(super::SYSTEM_BASE_UNITS >> 16, 16);
}

/// 任意の基準の単位を決められない理由 (機械のフォントの理由も全て) の扱わない使い方。結びつかなければ DialogFontUnbound、
/// 機械のフォントの寸法なら DialogFontUnmeasuredSize、他は DialogFontUnsized であること。
#[kani::proof]
#[kani::unwind(1)]
fn user_dialog_font_case() {
    use crate::win::gdi32::text::font::BaseUnitsError;
    use crate::win::gdi32::text::system::SystemError;
    let system = match kani::any::<u8>() % 4 {
        0 => SystemError::NoFace,
        1 => SystemError::Unsized,
        2 => SystemError::Styled,
        _ => SystemError::MissingGlyph,
    };
    let error = match kani::any::<u8>() % 4 {
        0 => BaseUnitsError::NotFont,
        1 => BaseUnitsError::Unbound,
        2 => BaseUnitsError::System(system),
        _ => BaseUnitsError::Unsized,
    };
    let case = super::font_case(error);
    match error {
        BaseUnitsError::Unbound => assert!(case == User32Case::DialogFontUnbound),
        BaseUnitsError::System(_) => assert!(case == User32Case::DialogFontUnmeasuredSize),
        BaseUnitsError::NotFont | BaseUnitsError::Unsized => assert!(case == User32Case::DialogFontUnsized),
    }
}

/// 色のメッセージの既定は WM_CTLCOLORMSGBOX から WM_CTLCOLORSTATIC のうち WM_CTLCOLORSCROLLBAR の他だけで、Edit と ListBox だけが
/// COLOR_WINDOW。任意の番号。
#[kani::proof]
#[kani::unwind(1)]
fn user_dialog_color_messages() {
    let message: u32 = kani::any();
    let color = super::own_class::color_of(message);
    assert_eq!(color.is_some(), (0x0132..=0x0138).contains(&message) && message != 0x0137);
    if let Some(color) = color {
        assert_eq!(color.index(), if message == 0x0133 || message == 0x0134 { 5 } else { 15 });
    }
}

/// IsDialogMessageA が自分で扱うメッセージは、キーの全てと、クライアントと枠のマウスの移動でないものだけ。任意の番号。
#[kani::proof]
#[kani::unwind(1)]
fn user_dialog_message_input() {
    let message: u32 = kani::any();
    let input = super::message::handles_input(message);
    let key = (0x0100..=0x0109).contains(&message);
    let client = (0x0200..=0x020E).contains(&message) && message != 0x0200;
    let frame = (0x00A0..=0x00AD).contains(&message) && message != 0x00A0;
    assert_eq!(input, key || client || frame);
}

/// 任意の様式とコードページで、932 の DS_SETFONT と DS_FIXEDSYS の揃った MS Shell Dlg だけが MS Shell Dlg 2 になること。
#[kani::proof]
#[kani::unwind(16)]
fn user_shell_face() {
    let style: u32 = kani::any();
    let page = if kani::any() { CodePage::Japanese } else { CodePage::Western };
    let replaced: &[u8] = b"MS Shell Dlg 2";
    let named: &[u8] = b"MS Shell Dlg";
    let want = if matches!(page, CodePage::Japanese) && style & 0x48 == 0x48 { replaced } else { named };
    assert_eq!(shell_face(style, named, page), want);
    assert_eq!(shell_face(style, b"MS UI Gothic", page), b"MS UI Gothic");
}

/// 見せるダイアログの WM_WINDOWPOSCHANGED の旗は、記録の無い 0x40000000 だけが前面か否かで違う。
#[kani::proof]
#[kani::unwind(1)]
fn user_dialog_shown_flags() {
    assert_eq!(super::show::shown_flags(true), 0x1000_1857);
    assert_eq!(super::show::shown_flags(false), super::show::shown_flags(true) | 0x4000_0000);
}
