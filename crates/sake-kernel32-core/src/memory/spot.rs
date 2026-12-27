//! 写像の実体のうち、書く内容の始まる所。

use sake_num::{host_len, len64};

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

/// 大きさ `whole` の実体の、先頭から `offset` バイト目。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Spot {
    /// 実体の大きさ。
    pub whole: u64,
    /// 先頭からのバイト数。実体の外でもよい。
    pub offset: u64,
}

impl Spot {
    /// ここへ書く `data` の、実体に収まる先頭の部分。実体の外なら `None`。
    ///
    /// # 契約
    /// - 後: 実体の終わりまでの `data` の先頭 @test(only_the_bytes_inside_the_section_are_written) @kani(mapped_writes_stay_inside_the_backing)
    #[must_use]
    pub fn inside(self, data: &[u8]) -> Option<&[u8]> {
        let room = self.whole.checked_sub(self.offset).filter(|room| *room != 0)?;
        let fits = u32::try_from(len64(data.len()).min(room)).map(host_len).ok()?;
        data.get(..fits)
    }
}
