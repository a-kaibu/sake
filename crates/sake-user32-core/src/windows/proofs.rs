//! 見えるかの一段の、任意の家族についての性質。

use sake_winapi::args::Hwnd;

use super::{Shown, shown_step};
use crate::window::Family;

/// IsWindowVisible の一段: 無いか隠れたウィンドウは見えず、見える親の無いウィンドウ (持ち主があってもよい) は見え、見える子は親で決まる。
#[kani::proof]
#[kani::unwind(1)]
fn user_family_shown_step() {
    let parent = Hwnd(kani::any());
    let family = match kani::any::<u8>() {
        0 => Family::Top,
        1 => Family::Owned { owner: parent },
        _ => Family::Child { parent, id: kani::any() },
    };
    assert_eq!(shown_step(None), Shown::No);
    assert_eq!(shown_step(Some((false, family))), Shown::No);
    assert_eq!(shown_step(Some((true, family))), if matches!(family, Family::Child { .. }) { Shown::Up(parent) } else { Shown::Yes });
}
