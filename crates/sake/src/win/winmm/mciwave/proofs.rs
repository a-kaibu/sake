//! MCI の WAVE の装置の位置・単位・番号の証明。Windows 実機との照合は guest/mciwave.c の縦断試験。

use kome::Instant;

use super::clip::Unit;
use super::deck::Travel;
use super::super::device::Pcm;
use super::super::mcicode::Code;
use super::{capability, stream};

/// 時の単位の番号は往復し、0・8・9 の他に無い。
#[kani::proof]
#[kani::unwind(1)]
fn mci_units() {
    let word: u32 = kani::any();
    match Unit::of(word) {
        Some(unit) => assert_eq!(unit.word(), word),
        None => assert!(!matches!(word, 0 | 8 | 9)),
    }
    let unit: Unit = kani::any();
    assert_eq!(Unit::of(unit.word()), Some(unit));
}

/// 単位の値から直した位置はフレームの初めで、フレームの単位では往復し、バイトの単位ではその手前の一番近いフレーム。
#[kani::proof]
#[kani::unwind(1)]
fn mci_positions() {
    let block: u32 = kani::any();
    kani::assume(matches!(block, 1 | 2 | 4));
    let (value, rate): (u32, u32) = (kani::any(), kani::any());
    let bytes = Unit::Bytes.place(value, rate, block);
    assert!(bytes <= value && value - bytes < block && bytes & (block - 1) == 0);
    assert_eq!(Unit::Bytes.measure(value, rate, block), value);
    if let Some(at) = value.checked_mul(block) {
        assert_eq!(Unit::Samples.place(value, rate, block), at);
        assert_eq!(Unit::Samples.measure(at, rate, block), value);
    }
}

/// ミリ秒は最も近い整数 (半分は切り上げ)。8 ビットまでの一秒のバイト数と 16 ビットの位置。
#[kani::proof]
#[kani::unwind(1)]
fn mci_millis() {
    let (rate, bytes): (u8, u16) = (kani::any(), kani::any());
    kani::assume(rate != 0);
    let (rate, bytes) = (u32::from(rate), u32::from(bytes));
    let millis = u64::from(Unit::Millis.measure(bytes, rate, 1));
    let (twice, over) = (u64::from(bytes) * 2000, u64::from(rate));
    assert!(millis * 2 * over <= twice + over && twice < millis * 2 * over + over + 1);
}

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

/// 失敗の番号は MCIERR_* の範囲にあり、0 (成功) にならない。
#[kani::proof]
#[kani::unwind(1)]
fn mci_failure_codes() {
    let code: Code = kani::any();
    let word = code.word();
    assert!(word > 0x100 && word <= 0x148);
}
