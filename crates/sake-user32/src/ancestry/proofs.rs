//! EnumChildWindows の範囲の証明。

use super::{Reach, top_reach};
use crate::desktop::DESKTOP;

/// EnumChildWindows の範囲: NULL は最上位だけ、デスクトップは子孫も、他の番号はそのウィンドウの子孫。任意の番号。
#[kani::proof]
#[kani::unwind(1)]
fn user_child_enum_reach() {
    let parent: u32 = kani::any();
    let reach = top_reach(parent);
    assert_eq!(reach == Some(Reach::Tops), parent == 0);
    assert_eq!(reach == Some(Reach::Descendants), parent == DESKTOP);
    assert_eq!(reach.is_none(), parent != 0 && parent != DESKTOP);
}
