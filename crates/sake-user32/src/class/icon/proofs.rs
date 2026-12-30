//! クラスの小さいアイコンの規則の Kani の検証。

use super::{Copied, first_small};
use sake::win::error::WinError;
use sake_user32_core::classes::{ClassIcons, Registration, Small};

/// 渡さなかったクラスだけが作る前で、作れた大きいアイコンからは一度で `Made` になってその最後のエラーを書き、作れなければ作る前のまま
/// ERROR_INVALID_CURSOR_HANDLE を書く。任意の二つのハンドルと、三つの作った結果。
#[kani::proof]
#[kani::unwind(1)]
fn user_class_small_icon() {
    let (big, small): (u32, u32) = kani::any();
    assert_eq!(ClassIcons::registered(Registration { big, small }).small == Small::Missing, small == 0);
    let error = if kani::any() { Some(WinError::SUCCESS) } else { None };
    assert!(first_small(Copied::Made(error)) == (Small::Made, error));
    assert!(first_small(Copied::Nothing) == (Small::Missing, Some(WinError::INVALID_CURSOR_HANDLE)));
}
