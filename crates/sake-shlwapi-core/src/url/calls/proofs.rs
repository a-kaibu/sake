//! URL の関数の答えの性質。Windows 実機の全ての行との照合は tests.rs。

use super::{E_INVALIDARG, E_UNEXPECTED, fitted, part_of};

/// 部分の番号は 1 から 6 だけを受け、収まる答えは終わりの 0 まで大きさの中にある。
#[kani::proof]
#[kani::unwind(1)]
fn url_answers() {
    let number: u32 = kani::any();
    match part_of(number) {
        Ok(_) => assert!((1..=6).contains(&number)),
        Err(error) => assert!(if number == 0 { error == E_INVALIDARG } else { number >= 7 && error == E_UNEXPECTED }),
    }
    let len: usize = kani::any();
    let room: u32 = kani::any();
    match fitted(len, room) {
        Some((value, true)) => assert!(value as usize == len && value < room),
        Some((value, false)) => assert!(value as usize == len + 1 && value > room),
        None => assert!(len >= u32::MAX as usize),
    }
}
