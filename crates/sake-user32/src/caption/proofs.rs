//! アイコンの種類・ウィンドウのアイコンの覚え・様式の変化が尋ねる条件・CreateIcon の大きさ・DestroyIcon の答えの Kani の検証。

use sake::win::error::WinError;

/// CreateIcon の大きさ: 負の高さは拒み、0 は ERROR_INVALID_PARAMETER、負の幅は最後のエラーを変えずに失敗、他はその大きさ。任意の幅と高さ。
#[kani::proof]
#[kani::unwind(1)]
fn user_icon_sized() {
    use crate::icons::{Sized, sized};
    let (width, height): (i32, i32) = (kani::any(), kani::any());
    match sized(width, height) {
        None => assert!(height < 0),
        Some(Sized::Fail(Some(error))) => assert!(error == WinError::INVALID_PARAMETER && height >= 0 && (width == 0 || height == 0)),
        Some(Sized::Fail(None)) => assert!(width < 0 && height > 0),
        Some(Sized::Make(w, h)) => assert!(width > 0 && height > 0 && i64::from(w) == i64::from(width) && i64::from(h) == i64::from(height)),
    }
}

/// WM_STYLECHANGED の既定の処理が送るもの: 様式と拡張様式では、題名の欄とメニューがある (か、様式から題名の欄を除いたメニューのある) ウィンドウはアイコンを尋ねた後ならいつもメニューの行の
/// 知らせ (尋ねる前は拒む)、題名の欄だけのウィンドウはまだ尋ねていなければアイコンを尋ねる。題名の欄の無いウィンドウは、値が変わらないか、
/// メニューも無くて拡張様式か全画面の装置の除くビットだけが変わるなら何も送らず、他の番号は値が変わらなければ何も送らない。任意の番号・様式・ウィンドウの形。
#[kani::proof]
#[kani::unwind(1)]
fn user_style_change_asks() {
    use crate::cases::User32Case;
    use crate::caption::{GWL_EXSTYLE, GWL_STYLE, StyleAnswer, style_change_answer};
    let (index, old, new): (u32, u32, u32) = (kani::any(), kani::any(), kani::any());
    let (captioned, menu, asked): (bool, bool, bool) = (kani::any(), kani::any(), kani::any());
    let measured = index == GWL_EXSTYLE || index == GWL_STYLE;
    let captioned_before = captioned || (menu && index == GWL_STYLE && old & 0x00C0_0000 == 0x00C0_0000);
    let silent = old == new || (!menu && (index == GWL_EXSTYLE || (old ^ new) & !crate::display::fullscreen::REMOVED == 0));
    match style_change_answer(index, [old, new], captioned, menu, asked) {
        Ok(StyleAnswer::InitMenu) => assert!(measured && captioned_before && menu && asked),
        Ok(StyleAnswer::AskIcons) => assert!(measured && captioned_before && !menu && !asked),
        Ok(StyleAnswer::Nothing) => assert!((measured && captioned_before && !menu && asked) || (silent && !(measured && captioned_before))),
        Err(User32Case::StyleChangedOtherIndex) => assert!(!measured && old != new),
        Err(User32Case::StyleChangedOtherWindow) => assert!(measured && ((captioned_before && menu && !asked) || (!captioned_before && !silent))),
        Err(_) => panic!("他の拒む形は無い"),
    }
}

/// DestroyIcon の答え: クラスの使わないアイコンだけが初めから TRUE、覚えておくのは小さいアイコンを作ったクラスの最初の一度だけで、
/// ウィンドウを作った後の二度目は TRUE、他の二度目は拒む。全ての使われ方。
#[kani::proof]
#[kani::unwind(1)]
fn user_icon_destroyed() {
    use crate::class::icon::Usage;
    let usage = match kani::any::<u8>() % 3 {
        0 => Usage::Free,
        1 => Usage::Registered,
        _ => Usage::Shown,
    };
    let held: Option<bool> = kani::any();
    match crate::icons::destroyed(usage, held) {
        Ok((gone, keep)) => {
            assert_eq!(gone, usage == Usage::Free || held.is_some());
            assert_eq!(keep, usage == Usage::Shown && held.is_none());
            assert!(held.is_none() || (usage == Usage::Shown && held == Some(true)));
        }
        Err(_) => assert!(held == Some(false) || (held.is_some() && usage != Usage::Shown)),
    }
}

/// 題名の欄のアイコンの場所は、WS_CAPTION の二つのビットと WS_SYSMENU の全てがあるときだけ。任意の様式。
#[kani::proof]
#[kani::unwind(1)]
fn user_shows_icon() {
    let style: u32 = kani::any();
    assert_eq!(crate::caption::shows_icon(style), style & 0x00C8_0000 == 0x00C8_0000);
}
