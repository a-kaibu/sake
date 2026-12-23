//! ウィンドウのアイコンの規則の証明。

use super::{Answer, ClassIcon, SmallIcon, WindowIcons, class_icon_error};
use crate::win::cases::User32Case;
use crate::win::error::WinError;

/// 任意の二つのアイコンの組。
fn any_icons() -> WindowIcons {
    WindowIcons { big: kani::any(), small: kani::any() }
}

/// WM_GETICON の答え: 答えるなら、その大きさのアイコンだけを返す。大きいアイコンだけを替えたウィンドウの ICON_SMALL2 は、そこから
/// 作ったアイコン。断るのは測っていない組と種類だけ。
#[kani::proof]
#[kani::unwind(1)]
fn user_icon_answers() {
    let icons = any_icons();
    let kind: u32 = kani::any();
    let expected = match (kind, icons.big != 0, icons.small != 0) {
        (0, _, _) => Ok(Answer::Set(icons.small)),
        (1, false, true) => Err(User32Case::BigIconFromSetSmallIcon),
        (1, _, _) => Ok(Answer::Set(icons.big)),
        (2, true, false) => Ok(Answer::Derived),
        (2, _, _) => Ok(Answer::Set(icons.small)),
        (_, _, _) => Err(User32Case::OtherGetIcon),
    };
    assert_eq!(icons.answer(kind), expected);
}

/// WM_SETICON: 通るなら、その大きさだけが新しいアイコンになり、前のアイコンが返り、直後の ICON_SMALL か ICON_BIG の答えは新しいアイコン。
#[kani::proof]
#[kani::unwind(1)]
fn user_icon_replaced() {
    let icons = any_icons();
    let (kind, icon): (u32, u32) = kani::any();
    let visible: bool = kani::any();
    match icons.replaced(kind, icon, visible) {
        Ok((next, old)) => {
            assert!(kind <= 1 && (icon != 0 || kind == 1 && icons.big != 0 && !visible));
            assert_eq!(next.answer(kind), Ok(Answer::Set(icon)));
            if kind == 1 {
                assert!(old == icons.big && next.small == icons.small && icons.small == 0);
            } else {
                assert!(old == icons.small && next.big == icons.big && icons.big == 0 && !visible);
            }
        }
        Err(User32Case::OtherSetIcon) => assert!(icon == 0 || kind > 1),
        Err(case) => {
            assert!(case == User32Case::SetIconOtherState);
            assert!(if kind == 1 { icons.small != 0 } else { icons.big != 0 || visible });
        }
    }
}

/// クラスの小さいアイコン: 資源のアイコンから作るのは一度だけで、その時だけ 0 を書く。二度目は何も変わらない。
/// IDI_APPLICATION のクラスは、使ったことの無い最初の一度だけ ERROR_INVALID_HANDLE を書く。
#[kani::proof]
#[kani::unwind(1)]
fn user_class_small_icon() {
    let handle: u32 = kani::any();
    let registered = SmallIcon::registered(handle);
    assert!(registered == if handle == 0 { SmallIcon::Absent } else { SmallIcon::Given(handle) });
    let used: bool = kani::any();
    let small = if kani::any() { SmallIcon::Made } else { registered };
    let made = class_icon_error(ClassIcon::Resource, small, used);
    if small == SmallIcon::Absent {
        assert!(made == (Some(WinError::SUCCESS), SmallIcon::Made));
        assert!(class_icon_error(ClassIcon::Resource, SmallIcon::Made, used) == (None, SmallIcon::Made));
    } else {
        assert!(made == (None, small));
    }
    assert!(class_icon_error(ClassIcon::None, small, used) == (None, small));
    let system = class_icon_error(ClassIcon::System, small, used);
    assert!(system == (if used { None } else { Some(WinError::INVALID_HANDLE) }, small));
}

/// クラスのアイコンの書き換え: 渡した小さいアイコンは大きいアイコンを替えても残る。渡していなければ、別の大きいアイコンに替えたときと、
/// 小さいアイコンを NULL にしたときだけ、新しい大きいアイコンから作り直して、その種類のエラーを書く。
#[kani::proof]
#[kani::unwind(3)]
fn user_class_icon_replaced() {
    let (old, new, given): (u32, u32, u32) = kani::any();
    let icon = if kani::any() { ClassIcon::None } else if kani::any() { ClassIcon::System } else { ClassIcon::Resource };
    let remade = match icon {
        ClassIcon::None => (SmallIcon::Absent, None),
        ClassIcon::System => (SmallIcon::Made, Some(WinError::INVALID_HANDLE)),
        ClassIcon::Resource => (SmallIcon::Made, Some(WinError::SUCCESS)),
    };
    let kept = SmallIcon::Given(given);
    assert!(kept.after_big(old, new, icon) == (kept, None));
    for small in [SmallIcon::Absent, SmallIcon::Made] {
        assert!(small.after_big(old, new, icon) == if old == new { (small, None) } else { remade });
    }
    assert!(SmallIcon::replaced(new, icon) == if new == 0 { remade } else { (SmallIcon::Given(new), None) });
}
