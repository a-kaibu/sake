//! アイコンの種類と、ウィンドウのアイコンの覚えの Kani の検証。

/// WM_GETICON の種類は 0・1・2 の三つだけで、語と行き来でき、尋ねる順は ICON_SMALL2・ICON_SMALL・ICON_BIG で終わる。任意の語。
#[kani::proof]
#[kani::unwind(1)]
fn user_icon_kind() {
    use super::Kind;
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
    use super::{Icons, Kind, Making};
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
