//! VerQueryValue と版の情報の資源が使う番地。番地は CPU と同じく 2^32 で回る。

/// 版の情報の資源か入れ物の始まりの番地。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Base(pub u32);

impl Base {
    /// `offset` バイト先の番地 (版の情報の資源の番地、入れ物の中の値の番地)。
    ///
    /// # 契約
    /// - 後: 始まりに `offset` を足して 2^32 で割った余り @test(sake::guests krkrpaths::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番地はどの値でも (足すだけ)
    #[must_use]
    pub const fn plus(self, offset: u32) -> u32 {
        self.0.wrapping_add(offset)
    }
}

/// 版の情報の入れ物で、文字の値の ANSI の写しを書く位置。写しは木と 4 バイトの印の後ろの、値の位置と同じだけ先にある。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Place {
    /// 入れ物の先頭からの位置。
    pub offset: u32,
    /// 番地。
    pub address: u32,
}

/// 木の後ろの印の位置の番地。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tree {
    /// 入れ物の番地。
    pub block: Base,
    /// 木のバイト数。
    pub len: usize,
    /// 木の後ろの印のバイト数。
    pub mark_len: usize,
}

impl Tree {
    /// 印 ("FE2X") の番地。
    ///
    /// # 契約
    /// - 拒む: 長さが 32 ビットに収まらなければ `None`
    /// - 後: 木のすぐ後ろ @test(sake::guests krkrpaths::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番地はどの値でも (足すだけ)
    #[must_use]
    pub fn mark(self) -> Option<u32> {
        Some(self.block.plus(u32::try_from(self.len).ok()?))
    }

    /// 木の中の位置 `at` の値の写し。
    ///
    /// # 契約
    /// - 拒む: 位置が 32 ビットに収まらなければ `None`
    /// - 後: `at` に木と印の長さを足した位置 @test(sake::guests krkrpaths::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 位置はどの値でも (越えれば None)
    #[must_use]
    pub fn copy_of(self, at: usize) -> Option<Place> {
        let offset = u32::try_from(at.checked_add(self.len)?.checked_add(self.mark_len)?).ok()?;
        Some(Place { offset, address: self.block.plus(offset) })
    }
}

#[cfg(test)]
mod tests;
