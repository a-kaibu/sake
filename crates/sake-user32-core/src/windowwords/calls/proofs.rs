//! 追加のバイトの語の、任意の位置についての性質。

use super::{exchanged, low_exchanged, piece_at};

/// 任意の長さ (6 バイトまで) の追加のバイトと任意の位置: 語は 2 バイトが収まる位置だけにあり、その位置の 2 バイトと同じ。
#[kani::proof]
#[kani::unwind(1)]
fn user_extra_word_fits() {
    let (mut bytes, length, offset): ([u8; 6], usize, u32) = (kani::any(), kani::any(), kani::any());
    kani::assume(length <= 6);
    let before = bytes;
    let word = piece_at::<2>(&mut bytes[..length], offset).copied();
    let start = usize::try_from(offset).unwrap();
    assert_eq!(word.is_some(), start < length && length - start >= 2);
    if let Some([low, high]) = word {
        assert_eq!((low, high), (before[start], before[start + 1]));
    }
}

/// 任意の 6 バイトと位置と値: 答えは前の語で、書き換えるのはその 2 バイトだけ。32 ビットの切れ端は 4 バイトが収まる位置だけにある。
#[kani::proof]
#[kani::unwind(7)]
fn user_extra_word_exchange() {
    let (mut bytes, offset, value): ([u8; 6], u32, Option<u16>) = (kani::any(), kani::any(), kani::any());
    let before = bytes;
    let old = exchanged(&mut bytes, offset, value);
    assert_eq!(old.is_some(), offset <= 4);
    assert_eq!(piece_at::<4>(&mut bytes.clone(), offset).is_some(), offset <= 2);
    for at in 0..6 {
        let from = u32::try_from(at).unwrap().wrapping_sub(offset);
        let written = if offset <= 4 { value.and_then(|value| value.to_le_bytes().get(from as usize).copied()) } else { None };
        assert_eq!(bytes[at], written.unwrap_or(before[at]));
        if let (Some(old), 0..=1) = (old, from) {
            assert_eq!(old >> (from * 8) & 0xFF, u32::from(before[at]));
        }
    }
}

/// 任意の値: 下の語だけが読まれ、書き換えても上の語は残る。
#[kani::proof]
#[kani::unwind(1)]
fn user_low_word_exchange() {
    let (word, value): (u32, Option<u16>) = (kani::any(), kani::any());
    let (old, new) = low_exchanged(word, value);
    assert_eq!(old, word % 0x1_0000);
    assert_eq!(new >> 16, word >> 16);
    assert_eq!(new & 0xFFFF, value.map_or(old, u32::from));
}
