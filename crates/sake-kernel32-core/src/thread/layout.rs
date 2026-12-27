//! スレッドのスタックと TLS の領域の番地。

use crate::memory::alloc::GRANULE;

/// 32 ビットのスレッドが開始関数に着くときに、スタックの底からあけるバイト数。
pub const FIRST_FRAME: u32 = 16;

/// 確保したスタック `[base, base + len)`。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stack {
    /// 先頭の番地。
    pub base: u32,
    /// バイト数。
    pub len: u32,
}

impl Stack {
    /// 底 (スタックの上の端) の番地。
    ///
    /// # 契約
    /// - 後: `base + len` (2^32 を法とする) @test(tests::the_first_frame_sits_under_the_top)
    #[must_use]
    pub const fn top(self) -> u32 {
        self.base.wrapping_add(self.len)
    }

    /// 開始関数に着くときの ESP。
    ///
    /// # 契約
    /// - 後: 底から [`FIRST_FRAME`] 下 @test(tests::the_first_frame_sits_under_the_top)
    #[must_use]
    pub const fn first_esp(self) -> u32 {
        self.below_top(FIRST_FRAME)
    }

    /// 底から `frame` バイト下の番地。
    ///
    /// # 契約
    /// - 後: `top - frame` (2^32 を法とする) @test(tests::the_first_frame_sits_under_the_top)
    #[must_use]
    pub const fn below_top(self, frame: u32) -> u32 {
        self.top().wrapping_sub(frame)
    }
}

/// ESP が、64 KiB の粒度に揃ったスタックの始めの位置にあるか。
///
/// # 契約
/// - 後: 粒度で割った余りが `GRANULE - FIRST_FRAME` のときだけ真 @test(tests::the_first_frame_sits_under_the_top)
#[must_use]
pub const fn at_first_frame(esp: u32) -> bool {
    esp % GRANULE == GRANULE.wrapping_sub(FIRST_FRAME)
}

/// TLS の初めの内容の範囲と、その後の 0 の埋め草。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Template {
    /// 初めの内容の始まり。
    pub start: u32,
    /// 初めの内容の終わり。
    pub end: u32,
    /// 埋め草のバイト数。
    pub zero_fill: u32,
}

/// TLS の領域の中の並び。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Plan {
    /// 写す初めの内容のバイト数。
    pub data: u32,
    /// 指し先の表の位置。
    pub table_at: u32,
    /// 領域に要るバイト数 (表の一欄まで)。
    pub bytes: u32,
}

impl Template {
    /// 内容と埋め草を領域の先頭に置き、指し先の表を `word` バイトの境に置く並び。
    ///
    /// # 契約
    /// - 前: `word` は 2 の冪 @caller
    /// - 拒む: 内容と埋め草や、表の一欄の終わりが 32 ビットに収まらなければ `None`
    /// - 後: 表は内容と埋め草より後で、`word` の倍数の最初の位置 @test(tests::the_pointer_table_follows_the_content)
    #[must_use]
    pub fn plan(self, word: u32) -> Option<Plan> {
        let data = self.end.wrapping_sub(self.start);
        let content = data.checked_add(self.zero_fill)?;
        let table_at = content.checked_add(word.wrapping_sub(1))? & !word.wrapping_sub(1);
        let bytes = table_at.checked_add(word)?;
        Some(Plan { data, table_at, bytes })
    }
}

impl Plan {
    /// `block` に置いた領域の中の指し先の表の番地。
    ///
    /// # 契約
    /// - 後: `block + table_at` (2^32 を法とする) @test(tests::the_pointer_table_follows_the_content)
    #[must_use]
    pub const fn table(self, block: u32) -> u32 {
        block.wrapping_add(self.table_at)
    }
}

/// 表の `index` 番の欄の番地。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Entry {
    /// 欄の番号。
    pub index: u32,
    /// 欄の幅。
    pub width: u32,
}

impl Entry {
    /// 表の先頭から欄までのバイト数。
    ///
    /// # 契約
    /// - 後: `index * width` (2^32 を法とする) @test(tests::entries_are_evenly_spaced)
    #[must_use]
    pub const fn offset(self) -> u32 {
        self.index.wrapping_mul(self.width)
    }

    /// `table` の先頭の表の欄の番地。
    ///
    /// # 契約
    /// - 後: `table + index * width` (2^32 を法とする) @test(tests::entries_are_evenly_spaced)
    #[must_use]
    pub const fn address(self, table: u32) -> u32 {
        table.wrapping_add(self.offset())
    }
}

#[cfg(test)]
mod tests;
