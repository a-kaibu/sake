//! GetRawInputData の大きさの答えの性質。Windows 実機との照合は guest/rawmsg.c の縦断試験。

use super::{Answer, data_answer};

/// 全ての大きさで: 書くのは入れ物があって足りるときだけ、大きさに触れないのは使えないハンドルを入れ物なしで尋ねたときと書いたとき。
#[kani::proof]
#[kani::unwind(1)]
fn raw_data_answers() {
    let needed: Option<u32> = kani::any();
    let buffer: bool = kani::any();
    let room: u32 = kani::any();
    match data_answer(needed, buffer, room) {
        Answer::Write(size) => assert!(buffer && needed == Some(size) && size <= room),
        Answer::Size(size) => assert!(!buffer && needed == Some(size)),
        Answer::Short(size) => assert!(buffer && needed.is_some_and(|needed| needed > room && needed.wrapping_add(8) == size)),
        Answer::Invalid(size) => assert!(needed.is_none() && size == buffer.then_some(room.wrapping_add(8))),
    }
}
