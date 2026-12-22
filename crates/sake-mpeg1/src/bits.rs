//! ビットの並びの読み取り (上のビットから)。終わりを過ぎた読み取りは [`Broken::Cut`] で、0 を補って続けない。

use crate::Broken;

/// 一度に覗けるビット数の上限 (どの位置からでも 4 バイトに収まる)。
const PEEK_MOST: u32 = 25;

/// バイト列 `data` を頭から読む位置。
#[derive(Clone, Copy, Debug)]
pub(crate) struct Bits<'a> {
    /// まだ読み切っていないバイト。
    rest: &'a [u8],
    /// `rest` の最初のバイトで読んだビット数 (8 未満)。
    used: u32,
}

impl<'a> Bits<'a> {
    /// `data` の頭から読む。
    ///
    /// # 契約
    /// - 後: 何も読んでいない位置 @test(reads_are_the_big_endian_number)
    ///
    /// 篩型で絞らない: 個数はどの値でも (残りの長さと比べるだけ)
    #[flux_rs::spec(fn(&[u8]) -> Bits)]
    pub(crate) const fn new(data: &'a [u8]) -> Bits<'a> {
        Bits { rest: data, used: 0 }
    }

    /// 残りのビット数 (u32 に収まらなければ u32 の最大)。
    ///
    /// # 契約
    /// - 後: 読んでいないビットの数 @test(reads_are_the_big_endian_number)
    ///
    /// 篩型で絞らない: 個数はどの値でも (残りの長さと比べるだけ)
    #[flux_rs::spec(fn(&Self) -> u32)]
    pub(crate) fn left(&self) -> u32 {
        // u32 に収まらない長さは、一度に進む幅よりずっと長い。
        u32::try_from(self.rest.len()).map_or(u32::MAX, |bytes| bytes.saturating_mul(8)).saturating_sub(self.used)
    }

    /// 1 ビットも読んでいない残りのバイト数。
    ///
    /// # 契約
    /// - 後: 読みかけのバイトは数えない @test(reads_are_the_big_endian_number)
    ///
    /// 篩型で絞らない: 長さはどの値でも (数えるだけ)
    #[flux_rs::spec(fn(&Self) -> usize)]
    pub(crate) const fn whole_bytes_left(&self) -> usize {
        if self.used == 0 { self.rest.len() } else { self.rest.len().saturating_sub(1) }
    }

    /// 次の `count` ビット (25 以下) を読まずに見る。終わりを過ぎるビットは 0。
    ///
    /// # 契約
    /// - 後: 続きの `count` ビットを上のビットから並べた数。位置は動かない @test(reads_are_the_big_endian_number) @kani(peek_is_the_bits)
    ///
    /// 篩型で絞らない: 個数はどの値でも (残りの長さと比べるだけ)
    #[flux_rs::spec(fn(&Self, u32) -> u32)]
    pub(crate) fn peek(&self, count: u32) -> u32 {
        let word = match *self.rest {
            [a, b, c, d, ..] => u32::from_be_bytes([a, b, c, d]),
            [a, b, c] => u32::from_be_bytes([a, b, c, 0]),
            [a, b] => u32::from_be_bytes([a, b, 0, 0]),
            [a] => u32::from_be_bytes([a, 0, 0, 0]),
            [] => 0,
        };
        word.wrapping_shl(self.used).checked_shr(32_u32.saturating_sub(count.min(PEEK_MOST))).unwrap_or(0)
    }

    /// `count` ビット進む。
    ///
    /// # 契約
    /// - 拒む: 残りが足りなければ [`Broken::Cut`] で、動かない
    /// - 後: 位置が `count` ビット進む @test(reads_are_the_big_endian_number)
    /// - 変える: self
    /// - 失敗: 変えうる self — 読めた所まで進む
    ///
    /// 篩型で絞らない: 個数はどの値でも (残りの長さと比べるだけ)
    #[flux_rs::spec(fn(&mut Self, u32) -> Result<(), Broken>)]
    pub(crate) fn skip(&mut self, count: u32) -> Result<(), Broken> {
        if count > self.left() {
            return Err(Broken::Cut);
        }
        let to = self.used.saturating_add(count);
        let bytes = usize::try_from(to / 8).map_err(|_| Broken::Cut)?;
        self.rest = self.rest.get(bytes..).ok_or(Broken::Cut)?;
        self.used = to % 8;
        Ok(())
    }

    /// 次の `count` ビット (25 以下) を読む。
    ///
    /// # 契約
    /// - 拒む: 残りが足りなければ [`Broken::Cut`] で、動かない
    /// - 後: 続きの `count` ビットを上のビットから並べた数で、位置が `count` ビット進む @test(reads_are_the_big_endian_number)
    /// - 変える: self
    /// - 失敗: 変えうる self — 読めた所まで進む
    ///
    /// 篩型で絞らない: 個数はどの値でも (残りの長さと比べるだけ)
    #[flux_rs::spec(fn(&mut Self, u32) -> Result<u32, Broken>)]
    pub(crate) fn take(&mut self, count: u32) -> Result<u32, Broken> {
        let value = self.peek(count);
        self.skip(count)?;
        Ok(value)
    }

    /// 次の 1 ビットが立っているか。
    ///
    /// # 契約
    /// - 拒む: 残りが無ければ [`Broken::Cut`]
    /// - 後: 次のビットで、位置が 1 ビット進む @test(reads_are_the_big_endian_number)
    /// - 変える: self
    /// - 失敗: 変えうる self — 読めた所まで進む
    pub(crate) fn flag(&mut self) -> Result<bool, Broken> {
        Ok(self.take(1)? != 0)
    }
}

#[cfg(kani)]
mod proofs;
#[cfg(test)]
pub(crate) mod tests;
