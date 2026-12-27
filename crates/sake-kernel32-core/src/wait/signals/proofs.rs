//! 印の関数が kome の合図に置く数。

use super::Mark;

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
