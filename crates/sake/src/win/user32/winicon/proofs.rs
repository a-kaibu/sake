//! クラスの小さいアイコンの規則の証明。

use super::{ClassIcon, SmallIcon, class_icon_error};
use crate::win::error::WinError;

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
