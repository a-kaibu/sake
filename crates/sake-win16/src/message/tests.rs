//! メッセージの引数の試験。

use proptest::prelude::*;

use super::{Head, Refused, Shape, Thin, Wide, answers_handle, narrow, shape, widen};
use crate::layout;
use crate::names::{Handles, Names};

const WINDOW: u32 = 0x1_0234;
const DEVICE: u32 = 0x5_0400;

#[test]
fn arguments_move_as_the_headers_say() {
    let mut names = Handles::default();
    assert_eq!((names.narrow(WINDOW), names.narrow(DEVICE)), (Some(0x234), Some(0x400)));
    // (32 ビットの番号・wParam・lParam、16 ビットの番号・wParam・lParam)。windowsx.h の FORWARD_WM_* の二つの形。
    let cases = [
        // WM_ACTIVATE (最小化した窓を、相手から)
        ([0x0006, 0x0001_0002, WINDOW], (0x0006, 2, 0x0001_0234)),
        // WM_COMMAND (部品の知らせとメニュー)
        ([0x0111, 0x0300_0065, WINDOW], (0x0111, 0x65, 0x0300_0234)),
        ([0x0111, 0x0065, 0], (0x0111, 0x65, 0)),
        // WM_CHARTOITEM と WM_VKEYTOITEM
        ([0x002F, 0x0004_0041, WINDOW], (0x002F, 0x41, 0x0004_0234)),
        ([0x002E, 0x0004_0026, WINDOW], (0x002E, 0x26, 0x0004_0234)),
        // WM_HSCROLL と WM_VSCROLL (SB_THUMBTRACK の位置 9) と WM_MENUCHAR (MF_SYSMENU)
        ([0x0114, 0x0009_0005, WINDOW], (0x0114, 5, 0x0234_0009)),
        ([0x0115, 0x0009_0005, 0], (0x0115, 5, 0x0009)),
        ([0x0120, 0x2000_0061, WINDOW], (0x0120, 0x61, 0x0234_2000)),
        // WM_PARENTNOTIFY (子 7 ができた、左ボタン)
        ([0x0210, 0x0007_0001, WINDOW], (0x0210, 1, 0x0007_0234)),
        ([0x0210, 0x0201, 0x0011_0022], (0x0210, 0x201, 0x0011_0022)),
        // WM_ERASEBKGND、WM_SETCURSOR、WM_ENTERIDLE
        ([0x0014, DEVICE, 0], (0x0014, 0x400, 0)),
        ([0x0020, WINDOW, 0x0200_0001], (0x0020, 0x234, 0x0200_0001)),
        ([0x0121, 2, WINDOW], (0x0121, 2, 0x234)),
        // WM_CTLCOLOR: 種類は MSGBOX 0、EDIT 1、LISTBOX 2、BTN 3、DLG 4、SCROLLBAR 5、STATIC 6
        ([0x0132, DEVICE, WINDOW], (0x0019, 0x400, 0x0000_0234)),
        ([0x0138, DEVICE, WINDOW], (0x0019, 0x400, 0x0006_0234)),
        // 3.1 より後のもの: WM_STYLECHANGING (GWL_STYLE、番地はそのまま)、WM_SETICON、WM_CONTEXTMENU、WM_CAPTURECHANGED
        ([0x007C, 0xFFFF_FFF0, 0x0019_FE00], (0x007C, 0xFFF0, 0x0019_FE00)),
        ([0x0080, 1, DEVICE], (0x0080, 1, 0x400)),
        ([0x007B, WINDOW, 0x0011_0022], (0x007B, 0x234, 0x0011_0022)),
        ([0x0215, 0, WINDOW], (0x0215, 0, 0x234)),
        // 数だけのもの
        ([0x0005, 1, 0x0140_0280], (0x0005, 1, 0x0140_0280)),
        ([0x0201, 1, 0x0140_0280], (0x0201, 1, 0x0140_0280)),
        ([0x0401, 0xFFFF, 0xFFFF_FFFF], (0x0401, 0xFFFF, 0xFFFF_FFFF)),
    ];
    for ([message, word, long], (thin_message, thin_word, thin_long)) in cases {
        let (wide, thin) = (Wide { message, word, long }, Thin { message: thin_message, word: thin_word, long: thin_long });
        assert_eq!((narrow(&mut names, wide), widen(&names, thin)), (Ok(thin), Ok(wide)), "{message:#x}");
    }
}

#[test]
fn structures_are_named() {
    let cases = [
        (0x0001, 0, Shape::Create),
        (0x000C, 0, Shape::Text),
        (0x000D, 80, Shape::Fill),
        (0x0024, 0, Shape::Struct(layout::MINMAX)),
        (0x002B, 5, Shape::Struct(layout::DRAW_ITEM)),
        (0x002C, 5, Shape::Struct(layout::MEASURE_ITEM)),
        (0x002D, 5, Shape::Struct(layout::DELETE_ITEM)),
        (0x0046, 0, Shape::Struct(layout::POSITION)),
        (0x0083, 0, Shape::Struct(layout::RECT)),
        (0x0083, 1, Shape::Sizes),
        (0x0214, 1, Shape::Struct(layout::RECT)),
        (0x0216, 0, Shape::Struct(layout::RECT)),
    ];
    let mut names = Handles::default();
    for (message, word, expected) in cases {
        assert_eq!(shape(Head { message, word }), Some(expected), "{message:#x}");
        // 番地はそのまま通る。
        let wide = Wide { message, word, long: 0x37_1234 };
        assert_eq!(narrow(&mut names, wide).and_then(|thin| widen(&names, thin)), Ok(wide));
    }
}

#[test]
fn unlisted_messages_are_refused() {
    let mut names = Handles::default();
    // 32 ビットに WM_CTLCOLOR は無く、WM_COPYDATA (プロセスの間の番地) と 16 ビットを超える番号は 16 ビットの形を持たない。
    for message in [0x0019, 0x004A, 0x1_0001] {
        assert_eq!(narrow(&mut names, Wide { message, word: 0, long: 0 }), Err(Refused::Unlisted), "{message:#x}");
    }
    // 種類は七つだけで、種類ごとの番号は 16 ビットに無い。
    for (message, long) in [(0x0019, 0x0007_0000), (0x0132, 0), (0x004A, 0)] {
        assert_eq!(widen(&names, Thin { message, word: 0, long }), Err(Refused::Unlisted), "{message:#x}");
    }
    assert_eq!((0x9_0000..0xF_0000).step_by(4).take_while(|value| names.narrow(*value).is_some()).count(), 0x3F81);
    names.forget(0x2000);
    let color = Wide { message: 0x0132, word: DEVICE, long: WINDOW };
    assert_eq!(narrow(&mut names, color), Err(Refused::Numbers));
    assert_eq!(names.wide(0x2000), DEVICE);
}

/// ホイールの回った量は 16 ビットの wParam に入らず、ボタンの状態だけが届く。
#[test]
fn wheel_messages_keep_the_buttons() {
    let mut names = Handles::default();
    let wheel = Wide { message: 0x020A, word: 0x0078_0004, long: 0x0011_0022 };
    assert_eq!(narrow(&mut names, wheel), Ok(Thin { message: 0x020A, word: 4, long: 0x0011_0022 }));
}

#[test]
fn some_answers_are_handles() {
    let handles: Vec<u32> = (0..0x1_0000).filter(|message| answers_handle(*message)).collect();
    assert_eq!(handles, [0x31, 0x37, 0x7F, 0x80, 0x132, 0x133, 0x134, 0x135, 0x136, 0x137, 0x138]);
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 色を尋ねるメッセージ (16 ビットでは一つの番号) と、書体とアイコンを尋ねるメッセージだけが、ハンドルを答える。
    #[test]
    fn questions_for_handles_are_answered_with_handles(message in prop_oneof![0..0x240_u32, any::<u32>()], device in 1..0x1_0000_u32) {
        let mut names = Handles::default();
        let asked = narrow(&mut names, Wide { message, word: device << 8, long: WINDOW });
        let colour = message != 0x19 && asked.is_ok_and(|thin| thin.message == 0x19);
        // WM_GETFONT、WM_QUERYDRAGICON、WM_GETICON、WM_SETICON
        prop_assert_eq!(answers_handle(message), colour || [0x31, 0x37, 0x7F, 0x80].contains(&message));
    }
}

/// ボタンの番号は、16 ビットでは `WM_USER` から (windows.h の BM_GETCHECK から BM_SETSTYLE)。
#[test]
fn button_messages_are_numbered_from_wm_user() {
    let mut names = Handles::default();
    for (wide, thin) in [(0x00F0, 0x0400), (0x00F1, 0x0401), (0x00F3, 0x0403), (0x00F4, 0x0404)] {
        let sent = narrow(&mut names, Wide { message: wide, word: 1, long: 0 });
        assert_eq!(sent, Ok(Thin { message: thin, word: 1, long: 0 }), "{wide:#x}");
        assert_eq!(widen(&names, Thin { message: thin, word: 1, long: 0 }), Ok(Wide { message: u32::from(thin), word: 1, long: 0 }), "{wide:#x}");
    }
}
