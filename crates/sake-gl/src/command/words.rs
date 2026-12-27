//! 呼び出しの語と数を、状態の持つ形にする。

use super::*;

/// 語 `word` を型 `T` にする。
///
/// # 契約
/// - 拒む: 型の語でなければ [`GlError::InvalidEnum`]
/// - 後: 語の値 @test(unknown_words_change_nothing)
pub(super) fn known<T>(value: Option<T>) -> Result<T, GlError> {
    value.ok_or(GlError::InvalidEnum)
}

/// 0 から 1 にした値。
///
/// # 契約
/// - 後: 0 から 1 @test(values_are_held_to_their_ranges)
pub(super) const fn unit(value: f32) -> f32 {
    value.clamp(0.0, 1.0)
}

/// `first` から続く `count` 個の語の中の、`word` の位置。
///
/// # 契約
/// - 拒む: 続きの外の語は `None`
/// - 後: `word - first` @test(unknown_words_change_nothing)
pub(super) fn index_from(word: u32, first: u32, count: usize) -> Option<usize> {
    usize::try_from(word.checked_sub(first)?).ok().filter(|index| *index < count)
}

/// 一つのバイトの範囲にした値。
///
/// # 契約
/// - 後: 負なら 0、255 を超えれば 255 @test(values_are_held_to_their_ranges)
pub(super) fn held(value: i32) -> u8 {
    let [low, _, _, _] = value.clamp(0, 255).to_le_bytes();
    low
}

/// ステンシルの値のうち、面が持つビット。
///
/// # 契約
/// - 後: 下の [`STENCIL_BITS`] ビット @test(values_are_held_to_their_ranges)
pub(super) const fn stencil(value: u32) -> u8 {
    const { assert!(STENCIL_BITS == 8, "ステンシルの一つの値は 1 バイト") };
    let [low, _, _, _] = value.to_le_bytes();
    low
}

/// 太さと大きさ。
///
/// # 契約
/// - 拒む: 0 以下なら [`GlError::InvalidValue`]
/// - 後: 渡された値 @test(values_are_held_to_their_ranges)
pub(super) fn thick(value: f32) -> Result<f32, GlError> {
    if value <= 0.0 { Err(GlError::InvalidValue) } else { Ok(value) }
}
