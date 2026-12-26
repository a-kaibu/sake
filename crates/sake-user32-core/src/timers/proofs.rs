/// 期限の後に見たタイマの次の時刻: 見た時刻より後で一周期以内の、期限から周期の倍数の時刻。
#[kani::proof]
#[kani::unwind(1)]
fn user_timer_fires_again() {
    use super::following;
    use kome::Instant;
    let (due, late, period): (u8, u8, u8) = kani::any();
    let Some(period) = core::num::NonZeroU64::new(u64::from(period)) else { return };
    let (due, looked) = (u64::from(due), u64::from(due) + u64::from(late));
    let next = following(Instant::from_nanos(due), period, Instant::from_nanos(looked)).nanos();
    assert!(next > looked && next - looked <= period.get());
    assert_eq!((next - due) % period.get(), 0);
}
