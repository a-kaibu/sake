//! 暗号の命令の値。レジスタの値から値を作る純粋な関数。

mod aes;
mod sha;

use crate::bits::{low32, low64, wide128};

pub use self::aes::{decrypt, encrypt, mix, restore, substitute, unmix};
pub use self::sha::{
    sha1_choose, sha1_majority, sha1_parity, sha1_rotate, sha1_schedule0, sha1_schedule1, sha256_high, sha256_low, sha256_schedule0,
    sha256_schedule1,
};

/// 二つのレジスタの値。欄の名前は命令の書く順の番号。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Two {
    /// 書き込み先で、一つ目の元。
    pub d: u128,
    /// 二つ目の元。
    pub n: u128,
}

/// 三つのレジスタの値。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Three {
    /// 書き込み先で、一つ目の元。
    pub d: u128,
    /// 二つ目の元。
    pub n: u128,
    /// 三つ目の元。
    pub m: u128,
}

/// 掛ける二つの値。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Factors {
    /// 一つ目。
    pub left: u64,
    /// 二つ目。
    pub right: u64,
}

/// 128 ビットの中の四つの語 (下から)。
fn words(value: u128) -> [u32; 4] {
    [0, 32, 64, 96].map(|at| low32(low64(value.wrapping_shr(at))))
}

/// 四つの語を並べた値。
fn pack(words: [u32; 4]) -> u128 {
    let [a, b, c, d] = words.map(|word| wide128(u64::from(word)));
    a | b.wrapping_shl(32) | c.wrapping_shl(64) | d.wrapping_shl(96)
}

/// 64 ビットどうしを、係数が 0 か 1 の多項式として掛けた積。
///
/// # 契約
/// - 後: 右の値の立っているビットの位置だけ左の値 をずらした値の排他的論理和 @test(sake-arm64::arm64 crypto::the_carryless_product_is_linear)
#[must_use]
pub const fn polynomial_multiply(factors: Factors) -> u128 {
    let (mut product, mut shifted, mut rest) = (0_u128, wide128(factors.left), factors.right);
    while rest != 0 {
        if !rest.is_multiple_of(2) {
            product ^= shifted;
        }
        shifted = shifted.wrapping_shl(1);
        rest = rest.wrapping_shr(1);
    }
    product
}
