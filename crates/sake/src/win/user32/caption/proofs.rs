//! 題名の欄の様式の証明 (cargo kani)。

/// WM_STYLECHANGED の既定の処理は、題名の欄があってメニューの無いウィンドウだけが、まだ尋ねていなければ尋ね、他のウィンドウは
/// 様式が変わらなければ尋ねない。任意の番号・様式・ウィンドウの形。
#[kani::proof]
#[kani::unwind(1)]
fn user_style_change_asks() {
    let (index, old, new): (u32, u32, u32) = (kani::any(), kani::any(), kani::any());
    let (captioned, menu, asked): (bool, bool, bool) = (kani::any(), kani::any(), kani::any());
    let answer = crate::win::user32::caption::style_change_asks(index, [old, new], captioned, menu, asked);
    let known = index == crate::win::user32::caption::GWL_EXSTYLE || index == crate::win::user32::caption::GWL_STYLE;
    let extended = index == crate::win::user32::caption::GWL_EXSTYLE;
    match answer {
        Ok(true) => assert!(known && captioned && !menu && !asked),
        Ok(false) => assert!((old == new && (!known || !captioned || asked)) || (known && !menu && (asked || !captioned) && (captioned || extended))),
        Err(crate::win::cases::User32Case::StyleChangedOtherIndex) => assert!(old != new && !known),
        Err(crate::win::cases::User32Case::StyleChangedOtherWindow) => assert!(known && ((menu && (old != new || (captioned && !asked))) || (!menu && !captioned && !extended && old != new))),
        Err(_) => panic!("他の拒む形は無い"),
    }
}

/// 題名の欄のアイコンの場所は、WS_CAPTION の二つのビットと WS_SYSMENU の全てがあるときだけ。任意の様式。
#[kani::proof]
#[kani::unwind(1)]
fn user_shows_icon() {
    let style: u32 = kani::any();
    assert_eq!(crate::win::user32::caption::shows_icon(style), style & 0x00C8_0000 == 0x00C8_0000);
}
