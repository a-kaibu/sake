//! Huffman の符号と圧縮のデータのビット (jdhuff.c)。

use crate::win::cases::Oleaut32Case;
use super::Refusal::{self, Invariant, Unsupported};

/// Huffman の表 (jdhuff.c の maxcode・valoffset の方式)。
#[derive(Clone, Debug, Default)]
pub(super) struct Huffman {
    /// 長さごとの最小の符号。
    min: [i32; 17],
    /// 長さごとの最大の符号 (その長さの符号が無ければ -1)。
    max: [i32; 17],
    /// 長さごとの、値の並びの中の最初の位置。
    first: [usize; 17],
    /// 値の並び。
    values: Vec<u8>,
}

impl Huffman {
    /// DHT の長さごとの数 `counts` と値の並びから表を作る。
    ///
    /// # 契約
    /// - 拒む: 長さごとの数の和が値の数と違う、または符号が長さに収まらなければ理由
    /// - 後: 正準の Huffman の符号の表 @test(sake::guests olepicture::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
    #[flux_rs::spec(fn(&[u8; 16], Vec<u8>) -> Result<Huffman, Refusal>)]
    pub(super) fn new(counts: &[u8; 16], values: Vec<u8>) -> Result<Huffman, Refusal> {
        let mut table = Huffman { min: [0; 17], max: [-1; 17], first: [0; 17], values };
        let mut code: i32 = 0;
        let mut at: usize = 0;
        for (index, count) in counts.iter().enumerate() {
            let length = index.wrapping_add(1);
            let count = usize::from(*count);
            *table.min.get_mut(length).ok_or(Invariant("Huffman の符号の長さ"))? = code;
            *table.first.get_mut(length).ok_or(Invariant("Huffman の符号の長さ"))? = at;
            if count > 0 {
                let last = code.wrapping_add(i32::try_from(count).map_err(|_| Invariant("Huffman の符号の数"))?).wrapping_sub(1);
                if last >= 1i32.wrapping_shl(u32::try_from(length).map_err(|_| Invariant("Huffman の符号の長さ"))?) {
                    return Err(Unsupported(Oleaut32Case::HuffmanCodeBeyondLength));
                }
                *table.max.get_mut(length).ok_or(Invariant("Huffman の符号の長さ"))? = last;
                code = last.wrapping_add(1);
                at = at.checked_add(count).ok_or(Invariant("Huffman の符号の数"))?;
            }
            code = code.wrapping_shl(1);
        }
        if at != table.values.len() {
            return Err(Unsupported(Oleaut32Case::HuffmanCountMismatch));
        }
        Ok(table)
    }
}

/// 圧縮のデータのビットを読む (0xFF 0x00 の詰め物を外す。印に出会えばそれ以上は読まない)。
pub(super) struct Bits<'a> {
    /// 全てのデータ。
    pub(super) data: &'a [u8],
    /// 次に読むバイトの位置。
    pub(super) at: usize,
    /// 読んだがまだ使っていないビット (上位から)。
    pub(super) buffer: u32,
    /// `buffer` の有効なビットの数。
    pub(super) count: u32,
}

impl Bits<'_> {
    /// 1 ビットを読む。
    ///
    /// # 契約
    /// - 拒む: 印かデータの終わりに出会って読むビットが無ければ理由 (libjpeg は 0 で埋めて警告する。Windows で測っていない)
    /// - 後: 次のビット @test(sake::guests olepicture::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 読んだバイトの後で止まる
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(&mut Self) -> Result<u32, Refusal>)]
    fn bit(&mut self) -> Result<u32, Refusal> {
        if self.count == 0 {
            let byte = *self.data.get(self.at).ok_or(Unsupported(Oleaut32Case::TruncatedData))?;
            if byte == 0xFF {
                let next = *self.data.get(self.at.wrapping_add(1)).ok_or(Unsupported(Oleaut32Case::TruncatedData))?;
                if next != 0 {
                    return Err(Unsupported(Oleaut32Case::MarkerInsideData));
                }
                self.at = self.at.wrapping_add(2);
            } else {
                self.at = self.at.wrapping_add(1);
            }
            self.buffer = u32::from(byte);
            self.count = 8;
        }
        self.count = self.count.wrapping_sub(1);
        Ok(self.buffer.wrapping_shr(self.count) & 1)
    }

    /// `n` ビット (16 以下) を符号なしの数として読む。
    ///
    /// # 契約
    /// - 拒む: `bit` に従う
    /// - 後: 次の `n` ビットを上位から並べた数 @test(sake::guests olepicture::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 読む途中で止まる
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(&mut Self, u8) -> Result<i32, Refusal>)]
    pub(super) fn number(&mut self, n: u8) -> Result<i32, Refusal> {
        let mut value: i32 = 0;
        for _ in 0..n {
            value = value.wrapping_shl(1) | i32::try_from(self.bit()?).map_err(|_| Invariant("ビット"))?;
        }
        Ok(value)
    }

    /// Huffman の符号を一つ読む。
    ///
    /// # 契約
    /// - 拒む: 16 ビットで終わらない符号か、`bit` の拒むものは理由
    /// - 後: 符号の値 @test(sake::guests olepicture::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 読む途中で止まる
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(&mut Self, &Huffman) -> Result<u8, Refusal>)]
    pub(super) fn decode(&mut self, table: &Huffman) -> Result<u8, Refusal> {
        let mut code = i32::try_from(self.bit()?).map_err(|_| Invariant("ビット"))?;
        for length in 1..=16usize {
            let max = *table.max.get(length).ok_or(Invariant("Huffman の符号の長さ"))?;
            if code <= max {
                let min = *table.min.get(length).ok_or(Invariant("Huffman の符号の長さ"))?;
                let offset = usize::try_from(code.wrapping_sub(min)).map_err(|_| Invariant("Huffman の符号"))?;
                let first = *table.first.get(length).ok_or(Invariant("Huffman の符号の長さ"))?;
                return table.values.get(first.wrapping_add(offset)).copied().ok_or(Unsupported(Oleaut32Case::ValueOutsideHuffmanTable));
            }
            code = code.wrapping_shl(1) | i32::try_from(self.bit()?).map_err(|_| Invariant("ビット"))?;
        }
        Err(Unsupported(Oleaut32Case::HuffmanCodeOver16Bits))
    }

    /// restart の印 (RSTn) を読む。残りのビットを捨てる。
    ///
    /// # 契約
    /// - 拒む: 次の 2 バイトが RST(`n` % 8) でなければ理由 (libjpeg は合わせ直す。Windows で測っていない)
    /// - 後: 印の後へ進み、ビットを空にする @test(sake::guests olepicture::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 読む途中で止まる
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(&mut Self, u32) -> Result<(), Refusal>)]
    pub(super) fn restart(&mut self, n: u32) -> Result<(), Refusal> {
        self.count = 0;
        let expected = 0xD0u8.wrapping_add(u8::try_from(n % 8).map_err(|_| Invariant("restart の番号"))?);
        if self.data.get(self.at) != Some(&0xFF) || self.data.get(self.at.wrapping_add(1)) != Some(&expected) {
            return Err(Unsupported(Oleaut32Case::RestartOutOfSequence));
        }
        self.at = self.at.wrapping_add(2);
        Ok(())
    }
}

/// DC・AC の差の値を符号付きにする (jdhuff.c の HUFF_EXTEND)。
///
/// # 契約
/// - 後: `size` ビットの値 `value` の上位のビットが 0 なら負の値 (value - 2^size + 1)、そうでなければ value @test(extend_matches_the_jpeg_rule) @kani(ole_picture_coefficients)
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(i32, u8) -> i32)]
pub(super) fn extend(value: i32, size: u8) -> i32 {
    if size == 0 {
        return 0;
    }
    let half = 1i32.wrapping_shl(u32::from(size).wrapping_sub(1));
    if value < half { value.wrapping_sub(half.wrapping_shl(1)).wrapping_add(1) } else { value }
}

#[cfg(test)]
mod tests {
    use super::extend;

    #[test]
    fn extend_matches_the_jpeg_rule() {
        assert_eq!(extend(0, 0), 0);
        assert_eq!(extend(0, 1), -1);
        assert_eq!(extend(1, 1), 1);
        assert_eq!(extend(0, 3), -7);
        assert_eq!(extend(3, 3), -4);
        assert_eq!(extend(4, 3), 4);
        assert_eq!(extend(7, 3), 7);
    }
}
