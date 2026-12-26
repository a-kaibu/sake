//! イベントの旗と、印の関数が kome の合図に置く数。ハンドルの種類と権利の見分け、待ちとの関係、最後のエラーと
//! Windows 実機との照合は guest/syncex.c・guest/resetevent.c の縦断試験。

use kome::SignalMode;

use super::{Mark, Recipe, flagged};

/// 立てる・下ろす・起こすで、合図は最後に 1・0・0 になり、起こすときだけ途中で 1 になる。
#[kani::proof]
#[kani::unwind(3)]
fn event_mark_counts() {
    let how = [Mark::Set, Mark::Reset, Mark::Pulse][usize::from(kani::any::<u8>() % 3)];
    let counts = how.counts();
    assert_eq!(counts.last(), Some(&u64::from(how == Mark::Set)));
    assert_eq!(counts.first(), Some(&u64::from(how != Mark::Reset)));
    assert_eq!(counts.len(), if how == Mark::Pulse { 2 } else { 1 });
}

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
