//! 絵の画素の行の並べ替え。

/// 上から下へ `row` バイトずつ `height` 行並ぶ画素を、`stride` バイトの行が下から上に並ぶ `bytes` バイトにする形。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BottomUp {
    /// 行の数。
    pub height: usize,
    /// 出力の行のバイトの数。
    pub stride: usize,
    /// 入力の行のバイトの数。
    pub row: usize,
    /// 出力の全体のバイトの数。
    pub bytes: usize,
}

impl BottomUp {
    /// `rows` を並べ替える (行の終わりは 0 で埋める)。
    ///
    /// # 契約
    /// - 拒む: `row` が 0 か `stride` を超える、`rows` の長さが行の数と合わない、出力が行に足りなければ `None`
    /// - 後: 下の行から、`stride` バイトずつ @test(the_rows_are_reversed)
    #[must_use]
    pub fn arranged(self, rows: &[u8]) -> Option<Vec<u8>> {
        let Self { height, stride, row, bytes } = self;
        if row == 0 || row > stride || row.checked_mul(height)? != rows.len() || stride.checked_mul(height)? > bytes {
            return None;
        }
        let mut pixels = vec![0; bytes];
        for (line, target) in rows.chunks_exact(row).rev().zip(pixels.chunks_exact_mut(stride)) {
            target.get_mut(..row)?.copy_from_slice(line);
        }
        Some(pixels)
    }
}

/// 一画素のバイトの数。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PixelBytes {
    /// 24 ビット。
    Three,
    /// 32 ビット。
    Four,
}

/// 横 `width` 画素の行のうち、画素のあるバイトの数。あふれれば `None`。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Row {
    /// 画素の数。
    pub width: usize,
    /// 一画素のバイトの数。
    pub pixel: PixelBytes,
}

impl Row {
    /// 画素のあるバイトの数。
    #[must_use]
    pub const fn used(self) -> Option<usize> {
        self.width.checked_mul(match self.pixel {
            PixelBytes::Three => 3,
            PixelBytes::Four => 4,
        })
    }
}

/// `stride` バイトの行ごとの、`used` バイトより後を 0 にする。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Padding {
    /// 行のバイトの数。
    pub stride: usize,
    /// 画素のあるバイトの数。
    pub used: usize,
}

impl Padding {
    /// `pixels` の詰め物を 0 にする。
    ///
    /// # 契約
    /// - 拒む: `stride` が 0 か `used` が `stride` を超えれば `None`
    /// - 後: 各行の `used` より後が 0 で、他は変わらない @test(padding_is_cleared)
    #[must_use]
    pub fn cleared(self, mut pixels: Vec<u8>) -> Option<Vec<u8>> {
        if self.stride == 0 || self.used > self.stride {
            return None;
        }
        for row in pixels.chunks_exact_mut(self.stride) {
            row.get_mut(self.used..)?.fill(0);
        }
        Some(pixels)
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::{BottomUp, Padding, PixelBytes, Row};

    proptest! {
        #[test]
        fn the_rows_are_reversed(height in 0..8_usize, row in 1..8_usize, pad in 0..4_usize, seed: u8) {
            let stride = row.saturating_add(pad);
            let rows: Vec<u8> = (0..=u8::MAX).cycle().map(|byte| byte.wrapping_add(seed)).take(row.saturating_mul(height)).collect();
            let shape = BottomUp { height, stride, row, bytes: stride.saturating_mul(height) };
            let found = shape.arranged(&rows);
            prop_assert!(found.is_some());
            let found = found.unwrap_or_default();
            for (line, target) in rows.chunks_exact(row).rev().zip(found.chunks_exact(stride)) {
                prop_assert_eq!(target.get(..row), Some(line));
                prop_assert!(target.iter().skip(row).all(|&byte| byte == 0));
            }
            prop_assert_eq!(shape.arranged(&[rows, vec![0]].concat()), None);
        }

        #[test]
        fn padding_is_cleared(width in 0..8_usize, pad in 1..4_usize, three: bool, height in 0..6_usize) {
            let pixel = if three { PixelBytes::Three } else { PixelBytes::Four };
            let used = Row { width, pixel }.used();
            prop_assert_eq!(used, Some(width.saturating_mul(if three { 3 } else { 4 })));
            let used = used.unwrap_or_default();
            let stride = used.saturating_add(pad);
            let cleared = Padding { stride, used }.cleared(vec![0xAB; stride.saturating_mul(height)]).unwrap_or_default();
            prop_assert_eq!(cleared.len(), stride.saturating_mul(height));
            for row in cleared.chunks_exact(stride) {
                prop_assert!(row.iter().take(used).all(|&byte| byte == 0xAB));
                prop_assert!(row.iter().skip(used).all(|&byte| byte == 0));
            }
        }
    }
}
