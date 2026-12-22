//! 見せるときの旗の証明。

use super::{SWP_NOZORDER, SWP_SHOWN_FOREGROUND, shown_flags};
use crate::win::user32::input::api::SWP_SHOWN;

/// Z 順の先頭へ動いていれば SWP_NOZORDER、前面か様式で隠した後なら更に前面の旗を足し、動いていないまま前面の組だけを拒む。
#[kani::proof]
#[kani::unwind(1)]
fn user_shown_flags() {
    let (raised, behind, restyled): (bool, bool, bool) = kani::any();
    match shown_flags(raised, behind, restyled) {
        Ok(flags) => {
            assert_eq!(flags & SWP_NOZORDER != 0, raised);
            assert_eq!(flags & SWP_SHOWN_FOREGROUND != 0, restyled || !behind);
            assert_eq!(flags & !(SWP_NOZORDER | SWP_SHOWN_FOREGROUND), SWP_SHOWN);
        }
        Err(_) => assert!(!raised && !behind),
    }
}
