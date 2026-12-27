//! 数字の置き換えの移し方の証明。

use super::{Setting, Words, applied};
use crate::itemize::{CONTEXTUAL, SUBSTITUTE};

/// 知らない置き換え方だけを断り、置き換え方と数字の言語の他のビットを変えないこと。
#[kani::proof]
#[kani::unwind(1)]
fn usp10_applied_digits() {
    let (languages, code, control, state): (u32, u32, u32, u16) = (kani::any(), kani::any(), kani::any(), kani::any());
    let found = applied(Setting { languages, code }, Words { control, state });
    assert_eq!(found.is_some(), code & 0xFF <= 3);
    if let Some(Words { control: word, state: bits }) = found {
        let (context, traditional) = (code & 0xFF == 0, matches!(code & 0xFF, 0 | 3));
        assert_eq!(word & 0xFFFF, if traditional { languages >> 16 } else { languages & 0xFFFF });
        assert_eq!(word & CONTEXTUAL != 0, context);
        assert_eq!((word ^ control) & !(CONTEXTUAL | 0xFFFF), 0);
        assert_eq!(bits & SUBSTITUTE != 0, code & 0xFF != 1);
        assert_eq!((bits ^ state) & !SUBSTITUTE, 0);
    }
}
