//! 投函の番号ごとの答えの証明。ゲストのメモリの読みと列に積む所は範囲外。

use sake_kernel32_core::codepage::CodePage;
use sake_kernel32_core::encoding::Encoding;
use sake_winapi::error::WinError;

use super::rules::{LAST_MESSAGE, PostTo, Posting, Words, posting};
use crate::cases::User32Case;

/// 投函の答え: 積む wParam は渡した値から文字の上位を落とすか DDL_POSTMSGS か 0x80000000 を足した値だけで、範囲を
/// 超える番号は INVALID_PARAMETER、WM_USER からの番号はそのまま積む。W 版の文字は ASCII の一文字だけを積む。任意の番号・wParam・lParam・宛先・二つの設定・二つの文字種。
#[kani::proof]
#[kani::unwind(1)]
fn user_posting() {
    let western: bool = kani::any();
    let pages = if western { CodePage::Western } else { CodePage::Japanese };
    let wide: bool = kani::any();
    let encoding = if wide { Encoding::Wide } else { Encoding::Ansi };
    let to = if kani::any() { PostTo::Window } else { PostTo::Thread };
    let message: u32 = kani::any();
    let [wparam, lparam]: [u64; 2] = kani::any();
    let character = matches!(message, 0x102 | 0x103 | 0x106 | 0x107 | 0x286);
    let word = matches!(message, 0x2F | 0x32 | 0xCC | 0x10F | 0x120 | 0x159);
    let answer = posting((encoding, pages), to, Words { message, wparam, lparam });
    if message > LAST_MESSAGE {
        assert_eq!(answer, Ok(Posting::Failed(WinError::INVALID_PARAMETER)));
    } else if message >= 0x400 {
        assert_eq!(answer, Ok(Posting::Queued { wparam }));
    }
    match answer {
        Ok(Posting::Queued { wparam: queued }) => {
            let want = match message {
                0x145 | 0x18D => wparam | 0x2000,
                0x60 if to == PostTo::Window => wparam | 0x8000_0000,
                _ if character => wparam & 0xFF,
                _ if word => wparam & 0xFFFF,
                _ => wparam,
            };
            assert_eq!(queued, want);
            assert!((western && !wide) || !(character || word) || queued < 0x80);
        }
        Ok(Posting::Dropped) => assert!(to == PostTo::Thread && matches!(message, 0x148 | 0x189)),
        Ok(Posting::Failed(_)) => assert!(message < 0x400 || message > LAST_MESSAGE),
        Err(User32Case::PostedPointer) => assert!(message < 0x400 && lparam != 0),
        Err(User32Case::PostedHandleMessage) => assert!(matches!(message, 0x230..=0x257 | 0x2E0..=0x349 | 0x3E0..=0x3FF)),
        Err(User32Case::PostedWideWord) => assert!(wide && (character || word) && wparam >= 0x80),
        Err(User32Case::PostedWideText) => assert!(!western && !wide && (character || word) && wparam & 0xFFFF >= 0x80),
        Err(_) => panic!("測っていない理由"),
    }
}
