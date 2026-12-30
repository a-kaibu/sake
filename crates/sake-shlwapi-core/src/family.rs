//! 関数の族 (A と W) と、族の単位の数からバイトの数への計算。

use sake_save::Save;

#[cfg(test)]
mod tests;

/// 文字列の族。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Family {
    /// A の関数 (既定の ANSI コードページのバイト)。
    Ansi,
    /// W の関数 (UTF-16 の単位)。
    Wide,
}

impl Family {
    /// `units` 単位のバイトの数。
    ///
    /// # 契約
    /// - 拒む: 32 ビットに収まらなければ `None`
    /// - 後: A は単位の数、W はその 2 倍 @test(units_take_their_width)
    #[must_use]
    pub fn bytes(self, units: usize) -> Option<u32> {
        let units = u32::try_from(units).ok()?;
        match self {
            Family::Ansi => Some(units),
            Family::Wide => units.checked_mul(2),
        }
    }

    /// 番地 `text` からの文字列の、`units` 単位目の番地。
    ///
    /// # 契約
    /// - 拒む: 位置が 32 ビットに収まらなければ `None`
    /// - 後: `text` から [`Family::bytes`] だけ先 (2^32 で回る) @test(units_take_their_width)
    #[must_use]
    pub fn place(self, text: u32, units: usize) -> Option<u32> {
        Some(text.wrapping_add(self.bytes(units)?))
    }

    /// `units` 単位の文字列と終わりの 0 のバイトの数。
    ///
    /// # 契約
    /// - 拒む: 32 ビットに収まらなければ `None`
    /// - 後: 一つ多い単位の [`Family::bytes`] @test(units_take_their_width)
    #[must_use]
    pub fn terminated(self, units: usize) -> Option<u32> {
        self.bytes(units.checked_add(1)?)
    }
}
