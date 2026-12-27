//! HeapSetInformation の決め方の全ての入力についての性質。Windows 実機との照合は guest/sysmisc.c の縦断試験。

use sake::win::ctx::FromArg as _;
use crate::heap::information::AfterHeap;
use crate::heap::information::HeapClass;
use crate::heap::information::Step;
use crate::heap::information::compatibility_answer;
use crate::heap::information::information_step;
use sake::win::api::TRUE;
use sake::win::error::WinError;

/// 範囲: information_step の全 u32 の種類・置き場・長さと compatibility_answer の全 u32 の値。
#[kani::proof]
#[kani::unwind(1)]
fn heap_set_information_steps() {
    let (raw, info, length, value): (u32, u32, u32, u32) = (kani::any(), kani::any(), kani::any(), kani::any());
    let step = information_step(HeapClass::from_arg(raw), info, length);
    match raw {
        1 => assert_eq!(step, Step::Done(TRUE)),
        3 if info == 0 => assert_eq!(step, Step::Fail(WinError::INVALID_PARAMETER)),
        3 => assert_eq!(step, Step::Unmeasured),
        0 if length < 4 => assert_eq!(step, Step::Heap(AfterHeap::TooShort)),
        0 => assert_eq!(step, Step::Heap(AfterHeap::ReadValue)),
        _ => assert_eq!(step, Step::Heap(AfterHeap::Done)),
    }
    assert_eq!(compatibility_answer(value), if value == 2 { None } else { Some(WinError::GEN_FAILURE) });
}
