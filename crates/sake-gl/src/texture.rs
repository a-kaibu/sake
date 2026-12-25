//! テクスチャの、色との合わせ方と座標の作り方 (kikizake の opengl の tex-*、Windows 実機。規則は docs/measured/opengl32.md)。

pub mod blend;
pub mod coords;

use crate::number::truncated;

/// 255 の逆数。
pub(crate) const INVERSE: f32 = 1.0 / 255.0;

/// 数 `value` の表す列挙の語。
///
/// # 契約
/// - 後: 0 へ寄せた整数の語 @test(sake-gl texture::tests::environments_are_read_back)
pub(crate) const fn chosen(value: f32) -> u32 {
    truncated(value).cast_unsigned()
}

#[cfg(test)]
mod tests;
#[cfg(kani)]
mod proofs;
