//! 題名の欄のアイコンの証明 (cargo kani)。

/// 題名の欄のアイコンを二度任意に替えた後: ICON_SMALL は小さいアイコン、ICON_BIG は大きいアイコン、ICON_SMALL2 は小さいアイコンか、
/// 無ければ大きいアイコンから作ったもの (大きいものも無ければ 0)。同じ大きいアイコンに替えても作り直さない。
#[kani::proof]
#[kani::unwind(3)]
fn user_icon_replaced() {
    use crate::win::user32::title_icons::{Slot, TitleIcons};
    let mut icons = TitleIcons::default();
    let mut slots = [0, 0];
    for _ in 0..2 {
        let (big, icon, made): (bool, u32, u32) = (kani::any(), kani::any(), kani::any());
        kani::assume(made != 0);
        let index = usize::from(!big);
        let before = icons;
        let (old, next, anew) = icons.replaced(if big { Slot::Big } else { Slot::Small }, icon);
        assert_eq!(old, slots[index]);
        slots[index] = icon;
        icons = if anew { next.with_made(made) } else { next };
        assert_eq!(anew, slots[1] == 0 && slots[0] != 0 && (!big || old != icon));
        assert_eq!((icons.answer(1), icons.answer(0)), (Some(slots[0]), Some(slots[1])));
        let small = icons.answer(2);
        if slots[1] != 0 {
            assert_eq!(small, Some(slots[1]));
        } else if slots[0] == 0 {
            assert_eq!(small, Some(0));
        } else if anew {
            assert_eq!(small, Some(made));
        } else {
            assert!(small == before.answer(2) && small != Some(0));
        }
    }
}

/// WM_GETICON の答え: ICON_SMALL・ICON_BIG・ICON_SMALL2 だけに答え、大きいアイコンだけを替えたウィンドウの ICON_SMALL2 は作ったアイコン。
#[kani::proof]
#[kani::unwind(1)]
fn user_icon_answers() {
    use crate::win::user32::title_icons::{Slot, TitleIcons};
    let (big, small, made, kind): (u32, u32, u32, u32) = kani::any();
    let icons = TitleIcons::default().replaced(Slot::Big, big).1.replaced(Slot::Small, small).1.with_made(made);
    let expected = match kind {
        0 => Some(small),
        1 => Some(big),
        2 => Some(if small == 0 { made } else { small }),
        _ => None,
    };
    assert_eq!(icons.answer(kind), expected);
}

/// 見えるウィンドウで通るのは、小さいアイコンの無いウィンドウの大きいアイコンを NULL でないものへ替えるときだけ。
#[kani::proof]
#[kani::unwind(1)]
fn user_title_icon_shown() {
    use crate::win::cases::User32Case;
    use crate::win::user32::title_icons::{Slot, TitleIcons, shown_case};
    let (big, small, icon): (u32, u32, u32) = kani::any();
    let icons = TitleIcons::default().replaced(Slot::Big, big).1.replaced(Slot::Small, small).1;
    let slot = if kani::any() { Slot::Big } else { Slot::Small };
    let expected = if slot == Slot::Big && small == 0 && icon != 0 { Ok(()) } else { Err(User32Case::SetIconOtherState) };
    assert_eq!(shown_case(icons, slot, icon), expected);
}
