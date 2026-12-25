//! MCI の WAVE の装置の位置・単位・番号の証明。Windows 実機との照合は guest/mciwave.c の縦断試験。

use kome::Instant;

use super::deck::Travel;
use super::super::device::Pcm;
use super::{capability, stream};

/// 止まっていれば時計に依らず、鳴っていれば始まりから終わりの間にあり、鳴り始めの時刻では動かない。
#[kani::proof]
#[kani::unwind(1)]
fn mci_wave_position() {
    let pcm = Pcm::new(1, 2, 22050, 88200, 4, 16).ok().unwrap();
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

/// 音の流れは番号ごとに違い、HWAVEOUT (奇数) とも DirectSound のバッファ (16 の倍数) とも重ならない。
#[kani::proof]
#[kani::unwind(1)]
fn mci_streams() {
    let (one, other): (u32, u32) = (kani::any(), kani::any());
    kani::assume(one < 0x1000_0000 && other < 0x1000_0000);
    assert_eq!(stream(one).0 & 15, 2);
    assert!(one == other || stream(one).0 != stream(other).0);
}
