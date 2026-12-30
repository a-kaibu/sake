//! 待ち方と時計。


use super::opening::fresh;
use sake_host_native::NativeHost;
use sake::host::{Clock, Ready, Resume, Transfers};

/// 要求が無ければ、終端を待つ口は限りまで眠る (要求は受けた時点で終端するので、他に待つものは無い)。
#[test]
fn a_native_wait_without_requests_sleeps_until_the_limit() {
    let dir = fresh();
    let mut host = NativeHost::new(dir.path().to_path_buf());
    let before = host.now();
    host.await_ready(Some(kome::Instant::from_nanos(before.nanos().saturating_add(2_000_000))));
    assert!(host.now().nanos() >= before.nanos().saturating_add(2_000_000), "限りまで眠る");
    assert_eq!(host.next_ready(), Ready::Idle);
}

/// 仮想の時計は命令と眠りでだけ進み (実時間で待たない)、壁時計は決まった時刻に仮想の時刻を足したもの。
#[test]
fn the_virtual_clock_moves_only_with_steps_and_sleeps() {
    let dir = fresh();
    let mut host = NativeHost::new(dir.path().to_path_buf()).with_virtual_clock();
    assert_eq!(host.now(), kome::Instant::ZERO);
    assert_eq!(host.wall(), sake::host::WallClock::FIXED);
    host.ran(sake::host::Work { steps: 1_500, pixels: 640 });
    assert_eq!(host.now().nanos(), 15_640);
    let started = std::time::Instant::now();
    host.sleep_until(kome::Instant::from_nanos(10_000_000_000));
    assert!(started.elapsed() < std::time::Duration::from_secs(1), "仮想の時計の眠りは実時間で待たない");
    assert_eq!(host.now().nanos(), 10_000_000_000);
    // 過去への眠りは時刻を戻さない。
    host.sleep_until(kome::Instant::from_nanos(5));
    assert_eq!(host.now().nanos(), 10_000_000_000);
    assert_eq!(host.wall().utc, sake::host::WallClock::FIXED.utc + 100_000_000);
    assert_eq!(host.wall().bias, -540);
}

/// 保存を開いたホストの時計は、実時間でも仮想でも保存した時刻から進み、実行の識別は保存した側より後になる。
#[test]
fn a_resumed_clock_goes_on_from_the_saved_time() {
    let dir = fresh();
    let (after, at) = (kome::InstanceId::new(4), kome::Instant::from_nanos(3_600_000_000_000));
    let mut real = NativeHost::new(dir.path().to_path_buf());
    assert_eq!(real.resume(after, at), kome::InstanceId::new(5));
    let now = real.now();
    assert!(now >= at && now.nanos() - at.nanos() < 600_000_000_000, "{now:?}");
    assert!(real.now() >= now);
    let mut simulated = NativeHost::new(dir.path().to_path_buf()).with_virtual_clock();
    assert_eq!(simulated.resume(after, at), kome::InstanceId::new(5));
    assert_eq!(simulated.now(), at);
}
