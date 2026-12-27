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

/// SetTimer の返す値は、ウィンドウのタイマの番号 0 のときだけ 1 になる。任意の番号。
#[kani::proof]
#[kani::unwind(1)]
fn user_timer_reply() {
    use super::calls::timer_reply;
    let (hwnd, id): (u32, u64) = (kani::any(), kani::any());
    let got = timer_reply(sake_winapi::args::Hwnd(hwnd), id);
    assert_eq!(got, if hwnd != 0 && id == 0 { 1 } else { id });
}
