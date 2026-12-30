//! ダイアログの規則の証明: 手続きの答えをそのまま返すメッセージ。テンプレートの名前の読み方は template/proofs.rs。

use super::defdlg::direct_result;
use super::shell_face;
use sake::run::CodePage;
use crate::cases::User32Case;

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

/// 任意の基準の単位を決められない理由 (機械のフォントの理由も全て) の扱わない使い方。結びつかなければ DialogFontUnbound、
/// 機械のフォントの寸法なら DialogFontUnmeasuredSize、他は DialogFontUnsized であること。
#[kani::proof]
#[kani::unwind(1)]
fn user_dialog_font_case() {
    use sake_gdi32::text::font::BaseUnitsError;
    use sake_gdi32::text::system::SystemError;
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
