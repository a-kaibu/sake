//! ADPCM の復号と圧縮の決まりの証明。Windows 実機との照合は guest/acmadpcm.c の縦断試験。

use super::pack::joined;
use super::{Ima, Ms, STEPS, narrow, nibbles};

/// 標本は近い方の端に収まり、バイトは上と下の 4 ビットに分かれる。
#[kani::proof]
#[kani::unwind(1)]
fn acm_adpcm_narrow() {
    let (value, byte): (i32, u8) = (kani::any(), kani::any());
    assert_eq!(i32::from(narrow(value)), value.clamp(-32768, 32767));
    let (high, low) = nibbles(byte);
    assert_eq!((high, low), (byte >> 4, byte & 15));
    assert_eq!(joined(high, low), byte);
}

/// 頭は番号が表の中のときだけ受け取る。一つの差分は、歩幅の決まった分だけ標本を動かして 16 ビットに収め、番号は表の中に留まる。
#[kani::proof]
#[kani::unwind(1)]
fn acm_ima_steps() {
    let (head, nibble): ([u8; 4], u8) = (kani::any(), kani::any());
    let [low, high, index, _] = head;
    let made = Ima::new(head);
    assert_eq!(made.is_some(), index <= 88);
    let Some(mut state) = made else { return };
    let (level, step) = (i32::from(i16::from_le_bytes([low, high])), STEPS[usize::from(index)]);
    let parts = i32::from(nibble & 7);
    let change = step / 8 + (parts / 4) * step + (parts / 2 % 2) * (step / 2) + (parts % 2) * (step / 4);
    let moved = if nibble & 8 == 0 { level + change } else { level - change };
    assert_eq!(i32::from(state.next(nibble)), moved.clamp(-32768, 32767));
    let grown = i32::from(index) + if parts < 4 { -1 } else { (parts - 3) * 2 };
    assert_eq!(i32::from(state.index), grown.clamp(0, 88));
}

/// 頭は係数の番号が表の中のときだけ受け取る。一つの差分の後、二つ前の標本は一つ前だったもの、一つ前は答えた標本で、歩幅は 16 以上。
#[kani::proof]
#[kani::unwind(1)]
fn acm_ms_steps() {
    let (pair, delta, last, before, nibble): (u8, i16, i16, i16, u8) = (kani::any(), kani::any(), kani::any(), kani::any(), kani::any());
    let made = Ms::new(super::Start { pair, delta, last, before });
    assert_eq!(made.is_some(), pair < 7);
    let Some(mut state) = made else { return };
    assert_eq!((state.delta, state.last, state.before), (i32::from(delta), last, before));
    let level = state.next(nibble);
    assert_eq!((state.last, state.before), (level, last));
    assert!(state.delta >= 16);
    if pair == 2 && nibble % 16 == 0 {
        assert_eq!(level, 0);
    }
}

/// 圧縮した差分は、動かす幅の和 (歩幅・その 1/2・その 1/4) が標本までの差を越えない最も大きいもので、向きは差の向き。頭は同じ状態に戻る。
#[kani::proof]
#[kani::unwind(4)]
fn acm_ima_pack() {
    let (head, target): ([u8; 4], i16) = (kani::any(), kani::any());
    let Some(mut state) = Ima::new(head) else { return };
    assert_eq!(Ima::new(state.head()), Some(state));
    let (step, distance) = (STEPS[usize::from(state.index)], i32::from(target) - i32::from(state.level));
    let mut decoder = state;
    let code = state.pack(target);
    decoder.next(code);
    assert!(code <= 15 && state == decoder);
    assert_eq!(code & 8 != 0, distance < 0);
    let reach = |parts: i32| (parts / 4) * step + (parts / 2 % 2) * (step / 2) + (parts % 2) * (step / 4);
    let parts = i32::from(code & 7);
    assert!(reach(parts) <= distance.abs());
    assert!(parts == 7 || distance.abs() < reach(parts + 1));
}

/// 圧縮した差分は、標本と見込みの差を歩幅で割って 0 の方へ切り捨てたもの。収まらなければ近い方の端。復号する側の状態も同じになる。
#[kani::proof]
#[kani::unwind(1)]
fn acm_ms_pack() {
    let (delta, last, target): (i16, i16, i16) = (kani::any(), kani::any(), kani::any());
    kani::assume(delta >= 16);
    let Some(mut state) = Ms::new(super::Start { pair: 2, delta, last, before: 0 }) else { return };
    let mut decoder = state;
    let code = state.pack(target);
    decoder.next(code);
    assert!(code <= 15 && state == decoder);
    let signed = if code > 7 { i32::from(code) - 16 } else { i32::from(code) };
    let (error, delta) = (i32::from(target), i32::from(delta));
    let left = error - signed * delta;
    match signed {
        7 => assert!(left >= 0),
        -8 => assert!(left <= 0),
        0 => assert!(left.abs() < delta),
        _ => assert!((signed > 0) == (error > 0) && left.abs() < delta && (left == 0 || (left > 0) == (error > 0))),
    }
}

/// 圧縮の始めの歩幅は 16 以上で、三つの標本が全て見込みのとおりなら 16。前の標本を一つずつ進めて見込む。
#[kani::proof]
#[kani::unwind(4)]
fn acm_ms_first_delta() {
    let (pair, start, next): (u8, [i16; 2], [i16; 3]) = (kani::any(), kani::any(), kani::any());
    kani::assume(pair != 1);
    let made = Ms::first_delta(pair, start, next);
    assert_eq!(made.is_some(), pair < 7);
    let Some(delta) = made else { return };
    assert!(delta >= 16);
    if pair == 2 {
        let total: i32 = next.iter().map(|level| i32::from(*level).abs()).sum();
        assert_eq!(i32::from(delta), (total / 12).max(16));
    }
}
