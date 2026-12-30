//! ChangeWindowMessageFilter の答え (`outcome`) の性質。Windows 実機との照合は guest/msgfilter.c の縦断試験。

use super::{Entry, Outcome, outcome};
use crate::cases::User32Case;

/// どの引数の組でも、guest/msgfilter.golden の規則どおりに答えるか断る。
#[kani::proof]
#[kani::unwind(1)]
fn user_message_filter_outcome() {
    let message: u32 = kani::any();
    let flag: u32 = kani::any();
    let entry = match kani::any::<u8>() % 3 {
        0 => None,
        1 => Some(Entry::Added),
        _ => Some(Entry::Removed),
    };
    let answer = outcome(sake_winapi::args::MessageNumber(message), sake_winapi::args::Flags(flag), entry);
    if flag > 3 {
        assert_eq!(answer, Err(User32Case::MessageFilterFlagUnmeasured));
    } else if message >= 0x1_0000 {
        assert_eq!(answer, if flag == 1 { Ok(Outcome::Invalid) } else { Err(User32Case::MessageFilterWideNotAdd) });
    } else if flag == 1 {
        assert_eq!(answer, Ok(Outcome::Becomes(message as u16, Entry::Added)));
    } else if flag == 2 {
        match entry {
            Some(Entry::Added) => assert_eq!(answer, Ok(Outcome::Becomes(message as u16, Entry::Removed))),
            Some(Entry::Removed) => assert_eq!(answer, Ok(Outcome::Invalid)),
            None => assert_eq!(answer, Err(User32Case::MessageFilterNeverAdded)),
        }
    } else {
        assert_eq!(answer, Ok(Outcome::Invalid));
    }
}
