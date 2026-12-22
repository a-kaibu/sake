//! クラスの小さいアイコンの規則の証明。

use super::{ClassIcon, SmallIcon, class_icon_error};
use crate::win::error::WinError;

/// クラスの小さいアイコン: 資源のアイコンから作るのは、題名の欄のあるウィンドウで一度だけで、その時だけ 0 を書く。二度目は何も変わらない。
/// IDI_APPLICATION のクラスは、使ったことの無い最初の一度だけ ERROR_INVALID_HANDLE を書く。
#[kani::proof]
#[kani::unwind(1)]
fn user_class_small_icon() {
    let handle: u32 = kani::any();
    let registered = SmallIcon::registered(handle);
    assert!(registered == if handle == 0 { SmallIcon::Absent } else { SmallIcon::Given });
    let (captioned, used): (bool, bool) = kani::any();
    let small = if kani::any() { SmallIcon::Made } else { registered };
    let made = class_icon_error(ClassIcon::Resource, small, captioned, used);
    if captioned && small == SmallIcon::Absent {
        assert!(made == (Some(WinError::SUCCESS), SmallIcon::Made));
        assert!(class_icon_error(ClassIcon::Resource, SmallIcon::Made, captioned, used) == (None, SmallIcon::Made));
    } else {
        assert!(made == (None, small));
    }
    assert!(class_icon_error(ClassIcon::None, small, captioned, used) == (None, small));
    let system = class_icon_error(ClassIcon::System, small, captioned, used);
    assert!(system == (if used { None } else { Some(WinError::INVALID_HANDLE) }, small));
}


