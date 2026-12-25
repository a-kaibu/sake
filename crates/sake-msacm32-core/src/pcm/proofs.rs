//! PCM の変換の決まり の証明。Windows 実機との照合は guest/acmpcm.c の縦断試験。

use std::num::NonZeroU32;

use super::{Bits, Channels, Pace, Pcm, fitting, lowered, raised, size};

/// 任意のチャンネル。
fn any_channels() -> Channels {
    if kani::any() { Channels::Mono } else { Channels::Stereo }
}

/// 任意の PCM。周波数は `rate`。
fn any_pcm(rate: NonZeroU32) -> Pcm {
    Pcm { channels: any_channels(), rate, bits: if kani::any() { Bits::Eight } else { Bits::Sixteen } }
}

/// 255 までの 0 でない周波数。
fn small_rate() -> NonZeroU32 {
    let rate: u8 = kani::any();
    kani::assume(rate != 0);
    NonZeroU32::new(u32::from(rate)).unwrap()
}

/// 大きさは、全てのフレームの数を周波数の比に掛けて切り上げたフレームの数。一フレームに満たなければ拒む。
#[kani::proof]
#[kani::unwind(1)]
fn acm_pcm_sizes() {
    let (from, to) = (any_pcm(small_rate()), any_pcm(small_rate()));
    kani::assume(from.rate.get() < 32 && to.rate.get() < 32);
    let bytes = u32::from(kani::any::<u8>() % 64);
    let frames = bytes / from.frame();
    match size(from, to, bytes) {
        None => assert_eq!(frames, 0),
        Some(bytes) => {
            let out = bytes / to.frame();
            assert_eq!(bytes % to.frame(), 0);
            assert!(out * from.rate.get() >= frames * to.rate.get());
            assert!((out - 1) * from.rate.get() < frames * to.rate.get());
        }
    }
}

/// 出力に収まる元のフレームを直しても、出力のフレームの数を越えない。もう一つ多ければ越える。
#[kani::proof]
#[kani::unwind(1)]
fn acm_pcm_room() {
    let (from, to) = (any_pcm(small_rate()), any_pcm(small_rate()));
    let room = u32::from(kani::any::<u8>());
    let frames = u32::try_from(fitting(from, to, room)).unwrap();
    let whole = room / to.frame();
    assert!(frames * to.rate.get() <= whole * from.rate.get());
    assert!((frames + 1) * to.rate.get() > whole * from.rate.get());
}

/// 一フレームの進みは、上げるときは先の周波数を足して並べた数の分の元の周波数を引き、下げるときはその逆。誤差は大きい方の周波数より小さいまま。
#[kani::proof]
#[kani::unwind(1)]
fn acm_pcm_pace() {
    let (from, to) = (small_rate(), small_rate());
    let larger = from.get().max(to.get());
    let mut pace = Pace::new(from, to);
    assert_eq!(pace.error, larger / 2);
    pace.error = u32::from(kani::any::<u8>());
    kani::assume(pace.error < larger);
    let before = pace.error;
    let many = pace.repeats();
    assert!(pace.error < larger);
    if to >= from {
        assert!(many >= 1);
        assert_eq!(before + to.get(), many * from.get() + pace.error);
    } else {
        assert!(many <= 1);
        assert_eq!(before + many * from.get(), to.get() + pace.error);
    }
}

/// 8 ビットは 128 を引いた 256 倍の高さで、戻すと同じ標本になる。16 ビットからは上の 8 ビット。
#[kani::proof]
#[kani::unwind(1)]
fn acm_pcm_levels() {
    let (value, level): (u8, i16) = (kani::any(), kani::any());
    assert_eq!(i32::from(raised(value)), (i32::from(value) - 128) * 256);
    assert_eq!(lowered(raised(value)), value);
    assert_eq!(i32::from(lowered(level)), (i32::from(level) + 32768) / 256);
}
