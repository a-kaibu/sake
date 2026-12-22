//! アイコンの種類・ウィンドウのアイコンの覚え・様式の変化が尋ねる条件・CreateIcon の大きさ・DestroyIcon の答えの Kani の検証。

use crate::win::error::WinError;

/// WM_GETICON の種類は 0・1・2 の三つだけで、語と行き来でき、尋ねる順は ICON_SMALL2・ICON_SMALL・ICON_BIG で終わる。任意の語。
#[kani::proof]
#[kani::unwind(1)]
fn user_icon_kind() {
    use crate::win::user32::caption::Kind;
    let word: u32 = kani::any();
    let kind = Kind::of(word);
    assert_eq!(kind.is_some(), word <= 2);
    if let Some(kind) = kind {
        assert_eq!(kind.word(), word);
        assert_eq!(kind.next().map(Kind::word), match word { 2 => Some(0), 0 => Some(1), _ => None });
    }
}

/// アイコンの覚え: 任意の三つの WM_SETICON の列の後で、大きいアイコンと置いた小さいアイコンは最後に置いたもの、ICON_SMALL2 は置いた
/// 小さいアイコンか、今の大きいアイコンから作ったもの。同じ大きいアイコンを置き直しても作り直さない。
#[kani::proof]
#[kani::unwind(4)]
fn user_icons_set() {
    use crate::win::user32::caption::{Icons, Kind, Making};
    use core::num::NonZeroU32;
    let mut icons = Icons::default();
    let (mut big, mut small) = (0, 0);
    let mut made: Option<(u32, u32)> = None;
    for _ in 0..3 {
        let (to_big, icon): (bool, u32) = (kani::any(), kani::any());
        let (after, making) = icons.set(to_big, NonZeroU32::new(icon));
        *(if to_big { &mut big } else { &mut small }) = icon;
        if small != 0 || big == 0 {
            made = None;
            assert_eq!(making, Making::Keep);
        }
        icons = match making {
            Making::Keep => after,
            Making::From(source) => {
                assert!(source.get() == big && small == 0 && made.is_none_or(|(from, _)| from != big));
                let handle: NonZeroU32 = kani::any();
                made = Some((big, handle.get()));
                after.made(handle)
            }
        };
        assert_eq!(icons.get(Kind::Big), big);
        assert_eq!(icons.get(Kind::Small), small);
        assert_eq!(icons.get(Kind::SmallOrMade), if small != 0 { small } else { made.map_or(0, |(_, handle)| handle) });
        assert!(made.is_none_or(|(from, _)| from == big));
    }
}

/// CreateIcon の大きさ: 負の高さは拒み、0 は ERROR_INVALID_PARAMETER、負の幅は最後のエラーを変えずに失敗、他はその大きさ。任意の幅と高さ。
#[kani::proof]
#[kani::unwind(1)]
fn user_icon_sized() {
    use crate::win::user32::icons::{Sized, sized};
    let (width, height): (i32, i32) = (kani::any(), kani::any());
    match sized(width, height) {
        None => assert!(height < 0),
        Some(Sized::Fail(Some(error))) => assert!(error == WinError::INVALID_PARAMETER && height >= 0 && (width == 0 || height == 0)),
        Some(Sized::Fail(None)) => assert!(width < 0 && height > 0),
        Some(Sized::Make(w, h)) => assert!(width > 0 && height > 0 && i64::from(w) == i64::from(width) && i64::from(h) == i64::from(height)),
    }
}

/// WM_STYLECHANGED の既定の処理が送るもの: 様式と拡張様式では、題名の欄とメニューがあるウィンドウはアイコンを尋ねた後ならいつもメニューの行の
/// 知らせ (尋ねる前は拒む)、題名の欄だけのウィンドウはまだ尋ねていなければアイコンを尋ね、題名の欄の無いウィンドウと他の番号は値が変わらなければ
/// 何も送らない。任意の番号・様式・ウィンドウの形。
#[kani::proof]
#[kani::unwind(1)]
fn user_style_change_asks() {
    use crate::win::cases::User32Case;
    use super::{GWL_EXSTYLE, GWL_STYLE, StyleAnswer, style_change_answer};
    let (index, old, new): (u32, u32, u32) = (kani::any(), kani::any(), kani::any());
    let (captioned, menu, asked): (bool, bool, bool) = (kani::any(), kani::any(), kani::any());
    let measured = index == GWL_EXSTYLE || index == GWL_STYLE;
    match style_change_answer(index, [old, new], captioned, menu, asked) {
        Ok(StyleAnswer::InitMenu) => assert!(measured && captioned && menu && asked),
        Ok(StyleAnswer::AskIcons) => assert!(measured && captioned && !menu && !asked),
        Ok(StyleAnswer::Nothing) => assert!((measured && captioned && !menu && asked) || (old == new && !(measured && captioned))),
        Err(User32Case::StyleChangedOtherIndex) => assert!(!measured && old != new),
        Err(User32Case::StyleChangedOtherWindow) => assert!(measured && ((captioned && menu && !asked) || (!captioned && old != new))),
        Err(_) => panic!("他の拒む形は無い"),
    }
}

/// DragAcceptFiles の拡張様式は、WS_EX_ACCEPTFILES だけを求めた値にし、他のビットを変えない。任意の様式と指定。
#[kani::proof]
#[kani::unwind(1)]
fn user_accept_files_style() {
    let (old, accept): (u32, bool) = (kani::any(), kani::any());
    let new = crate::win::user32::caption::accept_files_style(old, accept);
    let bit = crate::win::user32::caption::WS_EX_ACCEPTFILES;
    assert_eq!(new & !bit, old & !bit);
    assert_eq!(new & bit != 0, accept);
}

/// DestroyIcon の答え: クラスの使わないアイコンだけが初めから TRUE、覚えておくのは小さいアイコンを作ったクラスの最初の一度だけで、
/// ウィンドウを作った後の二度目は TRUE、他の二度目は拒む。全ての使われ方。
#[kani::proof]
#[kani::unwind(1)]
fn user_icon_destroyed() {
    use crate::win::user32::class::icon::Usage;
    let usage = match kani::any::<u8>() % 3 {
        0 => Usage::Free,
        1 => Usage::Registered,
        _ => Usage::Shown,
    };
    let held: Option<bool> = kani::any();
    match crate::win::user32::icons::destroyed(usage, held) {
        Ok((gone, keep)) => {
            assert_eq!(gone, usage == Usage::Free || held.is_some());
            assert_eq!(keep, usage == Usage::Shown && held.is_none());
            assert!(held.is_none() || (usage == Usage::Shown && held == Some(true)));
        }
        Err(_) => assert!(held == Some(false) || (held.is_some() && usage != Usage::Shown)),
    }
}
