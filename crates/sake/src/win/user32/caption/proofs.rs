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
/// 小さいアイコンか、今の大きいアイコンから作ったもの。同じ大きいアイコンを置き直しても作り直さず、
/// 小さいアイコンを NULL にすれば、前から無くても作り直す。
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
            Making::Keep => {
                assert!(to_big || small != 0 || big == 0);
                after
            }
            Making::From(source) => {
                assert!(source.get() == big && small == 0 && (!to_big || made.is_none_or(|(from, _)| from != big)));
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

/// WM_STYLECHANGED の既定の処理が送るもの: 様式と拡張様式では、題名の欄とメニューがある (か、様式から題名の欄を除いたメニューのある) ウィンドウはアイコンを尋ねた後ならいつもメニューの行の
/// 知らせ (尋ねる前は拒む)、題名の欄だけのウィンドウはまだ尋ねていなければアイコンを尋ねる。題名の欄の無いウィンドウは、値が変わらないか、
/// メニューも無くて拡張様式が変わるなら何も送らず、他の番号は値が変わらなければ何も送らない。任意の番号・様式・ウィンドウの形。
#[kani::proof]
#[kani::unwind(1)]
fn user_style_change_asks() {
    use crate::win::cases::User32Case;
    use crate::win::user32::caption::{GWL_EXSTYLE, GWL_STYLE, StyleAnswer, style_change_answer};
    let (index, old, new): (u32, u32, u32) = (kani::any(), kani::any(), kani::any());
    let (captioned, menu, asked): (bool, bool, bool) = (kani::any(), kani::any(), kani::any());
    let measured = index == GWL_EXSTYLE || index == GWL_STYLE;
    let captioned_before = captioned || (menu && index == GWL_STYLE && old & 0x00C0_0000 == 0x00C0_0000);
    let silent = old == new || (index == GWL_EXSTYLE && !menu);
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

/// 任意のアイコンの覚え。
fn any_icons() -> super::Icons {
    super::Icons { big: kani::any(), small: kani::any(), made: kani::any(), asked: kani::any() }
}

/// WM_GETICON の答え: ICON_BIG は大きいアイコン、ICON_SMALL2 は置いたか作った小さいアイコン、ICON_SMALL は作ったものなら 0。任意の覚え。
#[kani::proof]
#[kani::unwind(1)]
fn user_icon_answers() {
    use super::Kind;
    use core::num::NonZeroU32;
    let icons = any_icons();
    let (big, small) = (icons.big.map_or(0, NonZeroU32::get), icons.small.map_or(0, NonZeroU32::get));
    assert_eq!(icons.get(Kind::Big), big);
    assert_eq!(icons.get(Kind::SmallOrMade), small);
    assert_eq!(icons.get(Kind::Small), if icons.made { 0 } else { small });
}

/// WM_SETICON: 任意の覚えで、置いた種類の答えだけが新しいアイコンになり、もう一方の置いたアイコンは変わらず、尋ねた印は消える。
#[kani::proof]
#[kani::unwind(1)]
fn user_icon_replaced() {
    use super::Kind;
    use core::num::NonZeroU32;
    let icons = any_icons();
    let (to_big, icon): (bool, Option<NonZeroU32>) = kani::any();
    let (after, _) = icons.set(to_big, icon);
    let (set, other) = if to_big { (Kind::Big, Kind::Small) } else { (Kind::Small, Kind::Big) };
    assert_eq!(after.get(set), icon.map_or(0, NonZeroU32::get));
    assert_eq!(after.get(other), icons.get(other));
    assert!(!after.asked());
}

/// 題名の欄のアイコンの場所は、WS_CAPTION の二つのビットと WS_SYSMENU の全てがあるときだけ。任意の様式。
#[kani::proof]
#[kani::unwind(1)]
fn user_shows_icon() {
    let style: u32 = kani::any();
    assert_eq!(crate::win::user32::caption::shows_icon(style), style & 0x00C8_0000 == 0x00C8_0000);
}
