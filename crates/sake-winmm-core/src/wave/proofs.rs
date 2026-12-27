//! WAVE の再生の位置と能力の証明。

use super::open::Route;
use kome::Instant;

use super::pcm::{Pcm, WaveFormat};
use super::play::Travel;
use super::status::capability;

/// 止まっていれば時計に依らず、鳴っていれば始まりから終わりの間にあり、鳴り始めの時刻では動かない。
#[kani::proof]
#[kani::unwind(1)]
fn mci_wave_position() {
    let pcm = Pcm::new(WaveFormat { tag: 1, channels: 2, rate: 22050, avg: 88200, block: 4, bits: 16 }).ok().unwrap();
    let (base, end, now): (u32, u32, u64) = (kani::any(), kani::any(), kani::any());
    kani::assume(base <= end);
    let anchor: u64 = kani::any();
    let time = Instant::from_nanos(now);
    assert_eq!(Travel::Stopped { at: base }.position(pcm, end, time), base);
    assert_eq!(Travel::Paused { at: base }.position(pcm, end, time), base);
    let at = Travel::Playing { anchor: Instant::from_nanos(anchor), base }.position(pcm, end, time);
    assert!(base <= at && at <= end);
    assert!(now > anchor || at == base);
}

/// 能力の答えは真偽か、装置の種類。
#[kani::proof]
#[kani::unwind(1)]
fn mci_capabilities() {
    let item: u32 = kani::any();
    match capability(item) {
        Some(value) => assert!(if item == 4 { value == 0x20A } else { value <= 1 }),
        None => assert!(item == 0 || (item > 9 && item != 0x4001 && item != 0x4002)),
    }
}

/// 番号の先は 0 と WAVE_MAPPER だけで、先の番号から同じ先へ戻る。
#[kani::proof]
#[kani::unwind(1)]
fn wave_routes() {
    let id: u32 = kani::any();
    match Route::of(id) {
        Some(route) => assert_eq!(route.id(), id),
        None => assert!(id != 0 && id != u32::MAX),
    }
    let route: Route = kani::any();
    assert_eq!(Route::of(route.id()), Some(route));
}
