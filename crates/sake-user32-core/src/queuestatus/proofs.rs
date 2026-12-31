//! 列の状態の語の、任意の種類についての性質。

use super::status;

/// 任意の種類と印: 知らない種類があるときだけ断り、他は上位の語が列にあるもの、下位の語が新しいもので、尋ねない種類は出ない。
#[kani::proof]
#[kani::unwind(1)]
fn user_queue_status_flags() {
    let (flags, waiting, fresh): (u32, u32, u32) = kani::any();
    match status(flags, waiting, fresh) {
        None => assert!(flags & 0xFFFF_A200 != 0),
        Some(word) => {
            assert!(flags & 0xFFFF_A200 == 0);
            assert_eq!(word >> 16, waiting & flags);
            assert_eq!(word % 0x1_0000, fresh & flags);
        }
    }
}
