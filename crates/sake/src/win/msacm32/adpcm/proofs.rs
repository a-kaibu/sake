//! ADPCM の復号の決まり の証明。Windows 実機との照合は guest/acmadpcm.c の縦断試験。

use super::{Ima, Ms, STEPS, narrow, nibbles};

/// 標本は近い方の端に収まり、バイトは上と下の 4 ビットに分かれる。
#[kani::proof]
#[kani::unwind(1)]
fn acm_adpcm_narrow() {
    let (value, byte): (i32, u8) = (kani::any(), kani::any());
    assert_eq!(i32::from(narrow(value)), value.clamp(-32768, 32767));
    let (high, low) = nibbles(byte);
    assert_eq!((high, low), (byte >> 4, byte & 15));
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
    let made = Ms::new(pair, delta, last, before);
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
