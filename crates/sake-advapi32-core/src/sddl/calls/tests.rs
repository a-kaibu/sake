//! 文字列を記述子にする関数の性質。

use proptest::prelude::*;
use sake_winapi::alloc::SoleHeap;
use sake_winapi::args::{FromArg as _, Number};
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::portable::WordOut;
use sake_winapi::step::Answer;

use super::{convert_string_security_descriptor_a, convert_string_security_descriptor_w};
use crate::sid::convert::memory;

/// 文字列、記述子の受け取り先、大きさの受け取り先の番地。
const TEXT: u32 = 0x100;
const OUT: u32 = 0x40;
const SIZE: u32 = 0x48;

proptest! {
    /// 版と文字列の誤りは FALSE で、読めない文字列だけが大きさに 0 を書く。
    #[test]
    fn prop_a_rejected_text_leaves_the_receiver(revision in any::<u32>()) {
        let mut machine = SoleHeap::new();
        memory(&mut machine).write(Va::new(TEXT), b"X:\0\0\0\0").expect("書ける");
        memory(&mut machine).write(Va::new(SIZE), &7_u32.to_le_bytes()).expect("書ける");
        let args = (Va::new(TEXT), Number(revision), WordOut::from_arg(OUT), Va::new(SIZE));
        let done = convert_string_security_descriptor_a(&mut machine, args).expect("止まらない");
        let (error, size) = if revision == 1 { (WinError::INVALID_PARAMETER, 0) } else { (WinError::UNKNOWN_REVISION, 7) };
        prop_assert_eq!(done, Answer::fail(error, 0));
        prop_assert_eq!(memory(&mut machine).read::<4>(Va::new(SIZE)).expect("読める"), u32::to_le_bytes(size));
    }

    /// NULL の文字列は ERROR_INVALID_PARAMETER。
    #[test]
    fn prop_a_null_text_is_refused_first(revision in any::<u32>()) {
        let mut machine = SoleHeap::new();
        let args = (Va::new(0), Number(revision), WordOut::from_arg(OUT), Va::new(0));
        let done = convert_string_security_descriptor_w(&mut machine, args).expect("止まらない");
        prop_assert_eq!(done, Answer::fail(WinError::INVALID_PARAMETER, 0));
    }
}
