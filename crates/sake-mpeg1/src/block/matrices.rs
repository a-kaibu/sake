//! 量子化の行列と走査の順。

use sake_save::Save;
use crate::Broken;
use crate::bits::Bits;

/// 係数の並び (ジグザグ) の番目ごとの (縦, 横) の周波数を 縦 * 8 + 横 で並べたもの。JPEG の並びも同じ。
pub const ZIGZAG: [u8; 64] = [
    0, 1, 8, 16, 9, 2, 3, 10, 17, 24, 32, 25, 18, 11, 4, 5, 12, 19, 26, 33, 40, 48, 41, 34, 27, 20, 13, 6, 7, 14, 21, 28, 35, 42, 49, 56, 57, 50, 43,
    36, 29, 22, 15, 23, 30, 37, 44, 51, 58, 59, 52, 45, 38, 31, 39, 46, 53, 60, 61, 54, 47, 55, 62, 63,
];

/// 内だけのブロックの量子化の既定の行列 (2.4.3.2 節)、ジグザグの順。
pub(super) const INTRA: [u8; 64] = [
    8, 16, 16, 19, 16, 19, 22, 22, 22, 22, 22, 22, 26, 24, 26, 27, 27, 27, 26, 26, 26, 26, 27, 27, 27, 29, 29, 29, 34, 34, 34, 29, 29, 29, 27, 27, 29,
    29, 32, 32, 34, 34, 37, 38, 37, 35, 35, 34, 35, 38, 38, 40, 40, 40, 48, 48, 46, 46, 56, 56, 58, 69, 69, 83,
];

/// 量子化の行列の組。どちらも読んだ順 (ジグザグ)。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub(crate) struct Matrices {
    #[save(1)]
    pub(super) intra: [u8; 64],
    #[save(2)]
    pub(super) difference: [u8; 64],
}

impl Matrices {
    /// シーケンスヘッダの行列の部分を読む。
    ///
    /// # 契約
    /// - 拒む: 途中で終われば [`Broken::Cut`]
    /// - 後: 書かれた行列。書かれていなければ既定の行列 @test(matrices_default_or_follow_the_stream)
    /// - 失敗: 変えうる bits — 読めた所まで進む
    pub(crate) fn read(bits: &mut Bits<'_>) -> Result<Matrices, Broken> {
        Ok(Matrices { intra: read_matrix(bits, INTRA)?, difference: read_matrix(bits, [16; 64])? })
    }
}

/// 印が立っていれば続く 64 個の値、立っていなければ `otherwise`。
///
/// # 契約
/// - 拒む: 途中で終われば [`Broken::Cut`]
/// - 後: 使う行列 @test(matrices_default_or_follow_the_stream)
/// - 失敗: 変えうる bits — 読めた所まで進む
#[flux_rs::spec(fn(&mut Bits, [u8; _]) -> Result<[u8; _], Broken>)]
pub(super) fn read_matrix(bits: &mut Bits<'_>, otherwise: [u8; 64]) -> Result<[u8; 64], Broken> {
    let mut matrix = otherwise;
    if bits.flag()? {
        for value in &mut matrix {
            *value = u8::try_from(bits.take(8)?).map_err(|_| Broken::Header)?;
        }
    }
    Ok(matrix)
}
