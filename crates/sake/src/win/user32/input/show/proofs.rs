//! 見せるときの旗の証明。

use super::{SWP_NOZORDER, SWP_SHOWN_FOREGROUND, shown_flags};
use crate::win::user32::input::api::SWP_SHOWN;

/// IME のウィンドウをもう並べてあれば SWP_NOZORDER、前面か様式で隠した後なら更に前面の旗を足し、並べ直すのに前面の組だけを拒む。
#[kani::proof]
#[kani::unwind(1)]
fn user_shown_flags() {
    let (sorted, behind, restyled): (bool, bool, bool) = kani::any();
    match shown_flags(sorted, behind, restyled) {
        Ok(flags) => {
            assert_eq!(flags & SWP_NOZORDER != 0, sorted);
            assert_eq!(flags & SWP_SHOWN_FOREGROUND != 0, restyled || !behind);
            assert_eq!(flags & !(SWP_NOZORDER | SWP_SHOWN_FOREGROUND), SWP_SHOWN);
        }
        Err(_) => assert!(!sorted && !behind),
    }
}
