//! イベントの旗。ハンドルの種類と権利の見分け、待ちとの関係、最後のエラーと
//! Windows 実機との照合は guest/syncex.c・guest/resetevent.c の縦断試験。

use kome::SignalMode;

use super::{Recipe, flagged};

/// 旗は 0 から 3 だけを受け取り、1 が手動、2 が初めの合図。
#[kani::proof]
#[kani::unwind(1)]
fn event_flags() {
    let flags: u32 = kani::any();
    match flagged(flags) {
        Some(Recipe::Event { mode, set }) => {
            assert!(flags <= 3);
            assert_eq!(matches!(mode, SignalMode::Keep), flags % 2 == 1);
            assert_eq!(set, flags >= 2);
        }
        Some(_) => panic!("イベントでない種類"),
        None => assert!(flags > 3),
    }
}
