//! 流れの Kani ハーネス。

use crate::stream::{Still, refused, status, still};

/// STATSTG: 任意の大きさで、種類と大きさの語の他は全て 0。
#[kani::proof]
#[kani::unwind(73)]
fn ole_stream_status() {
    let size: u32 = kani::any();
    let words = status(size);
    let mut index = 0;
    while index < words.len() {
        let expected = match index {
            4 => 2,
            8..=11 => size.to_le_bytes()[index - 8],
            _ => 0,
        };
        assert_eq!(words[index], expected);
        index += 1;
    }
}

/// 流れの関数の決まった答え: 任意の番地で NULL だけを E_INVALIDARG で断り、状態に触れない四つの方法は二つの答えのどちらか。
#[kani::proof]
#[kani::unwind(1)]
fn ole_stream_answers() {
    let pointer: u32 = kani::any();
    match refused(pointer) {
        Some(answer) => assert!(pointer == 0 && answer == 0x8007_0057),
        None => assert!(pointer != 0),
    }
    assert_eq!((still(Still::Commit), still(Still::Revert)), (0, 0));
    assert_eq!((still(Still::LockRegion), still(Still::UnlockRegion)), (0x8003_0001, 0x8003_0001));
}
