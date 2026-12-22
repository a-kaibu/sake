//! 追加のバイトの語の、任意の位置についての性質。

use super::word_at;

/// 任意の長さ (6 バイトまで) の追加のバイトと任意の位置: 語は 2 バイトが収まる位置だけにあり、その位置の 2 バイトと同じ。
#[kani::proof]
#[kani::unwind(1)]
fn user_extra_word_fits() {
    let (mut bytes, length, offset): ([u8; 6], usize, u32) = (kani::any(), kani::any(), kani::any());
    kani::assume(length <= 6);
    let before = bytes;
    let word = word_at(&mut bytes[..length], offset).copied();
    let start = usize::try_from(offset).unwrap();
    assert_eq!(word.is_some(), start < length && length - start >= 2);
    if let Some([low, high]) = word {
        assert_eq!((low, high), (before[start], before[start + 1]));
    }
}
