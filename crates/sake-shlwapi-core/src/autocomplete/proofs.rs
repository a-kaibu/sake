//! SHAutoComplete の答えの規則 (`unattached`) の、任意の旗と二つの条件についての性質。Windows 実機との照合は
//! guest/comboedit.c の縦断試験。

use super::{E_OUTOFMEMORY, Found, SHACF_FILESYS_ONLY, unattached};
use crate::cases::ShlwapiCase;

/// 答えるのは SHACF_FILESYS_ONLY だけの旗で、COM を初期化していないスレッドの Edit のときだけで、答えは E_OUTOFMEMORY。
/// 旗の確かめが先。
#[kani::proof]
#[kani::unwind(1)]
fn autocomplete_refusals() {
    let flags: u32 = kani::any();
    let edit: bool = kani::any();
    let com: bool = kani::any();
    match unattached(flags, Found { edit, com }) {
        Ok(answer) => assert!(answer == E_OUTOFMEMORY && flags == SHACF_FILESYS_ONLY && edit && !com),
        Err(ShlwapiCase::UnmeasuredAutoCompleteFlags) => assert!(flags != SHACF_FILESYS_ONLY),
        Err(ShlwapiCase::UnmeasuredAutoCompleteWindow) => assert!(flags == SHACF_FILESYS_ONLY && !edit),
        Err(ShlwapiCase::AutoCompleteWithCom) => assert!(flags == SHACF_FILESYS_ONLY && edit && com),
        Err(
            ShlwapiCase::BrokenText
            | ShlwapiCase::CopyBeyondStream
            | ShlwapiCase::FdsaForeignItems
            | ShlwapiCase::FdsaShape
            | ShlwapiCase::LastOutsideText
            | ShlwapiCase::LongPath
            | ShlwapiCase::MarshaledStream
            | ShlwapiCase::NotMemoryStream
            | ShlwapiCase::NullStreamOut
            | ShlwapiCase::OtherCopyTarget
            | ShlwapiCase::OutOfHeap
            | ShlwapiCase::SharedWithOtherProcess
            | ShlwapiCase::UnknownShared
            | ShlwapiCase::UnmappableText
            | ShlwapiCase::UnmeasuredNullPath
            | ShlwapiCase::UnmeasuredWeights
            | ShlwapiCase::UnreadablePath
            | ShlwapiCase::UnreadableText
            | ShlwapiCase::UnreadableStreamData
            | ShlwapiCase::UnwritablePath,
        ) => {
            panic!("SHAutoComplete はほかの関数の使い方で拒まない")
        }
    }
}
