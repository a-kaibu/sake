//! 書体の GDEF の表の、結合する記号のグリフの組。グリフの組み替え (GSUB) は sake-shape が行う。

/// 表の一部。位置はその初めから数える。
#[derive(Clone, Copy)]
struct Part<'a>(&'a [u8]);

impl<'a> Part<'a> {
    /// 位置 `at` の 16 ビットの数。
    ///
    /// # 契約
    /// - 拒む: 表の外なら `None`
    /// - 後: ビッグエンディアンの数 @test(marks_are_read_from_their_table)
    ///
    /// 篩型で絞らない: 位置はどの値でも (範囲を確かめる)
    #[flux_rs::spec(fn(&Self, usize) -> Option<u16>)]
    fn word(&self, at: usize) -> Option<u16> {
        self.0.get(at..)?.first_chunk().map(|bytes| u16::from_be_bytes(*bytes))
    }

    /// 位置 `at` から `index` 番目の 16 ビットの数。
    ///
    /// # 契約
    /// - 拒む: 表の外なら `None`
    /// - 後: [`Part::word`] の値 @test(marks_are_read_from_their_table)
    ///
    /// 篩型で絞らない: 位置はどの値でも (範囲を確かめる)
    #[flux_rs::spec(fn(&Self, usize, usize) -> Option<u16>)]
    fn nth(&self, at: usize, index: usize) -> Option<u16> {
        self.word(index.checked_mul(2)?.checked_add(at)?)
    }

    /// 初めから `offset` の所の部分。
    ///
    /// # 契約
    /// - 拒む: 表の外なら `None`
    /// - 後: そこから終わりまで @test(marks_are_read_from_their_table)
    ///
    /// 篩型で絞らない: 位置はどの値でも (範囲を確かめる)
    #[flux_rs::spec(fn(&Self, usize) -> Option<Self>)]
    fn at(&self, offset: usize) -> Option<Part<'a>> {
        self.0.get(offset..).map(Part)
    }

    /// 位置 `at` の 16 ビットの数だけ進んだ所の部分。
    ///
    /// # 契約
    /// - 拒む: 表の外なら `None`
    /// - 後: [`Part::at`] の部分 @test(marks_are_read_from_their_table)
    ///
    /// 篩型で絞らない: 位置はどの値でも (範囲を確かめる)
    #[flux_rs::spec(fn(&Self, usize) -> Option<Self>)]
    fn follow(&self, at: usize) -> Option<Part<'a>> {
        self.at(usize::from(self.word(at)?))
    }
}

/// GDEF の表 `table` で、グリフ `glyph` が結合する記号の組か。
///
/// # 契約
/// - 拒む: 読めない表なら `None`
/// - 後: グリフの組 (GlyphClassDef) が 3 なら真。組の表が無いか、どの組にも無いグリフは偽 @test(marks_are_read_from_their_table) @test(sake::guests dwcluster::the_default_host_matches_windows)
///
/// 篩型で絞らない: 表もグリフもどの値でも (範囲を確かめる)
#[flux_rs::spec(fn(&[u8], u16) -> Option<bool>)]
pub(in crate::win::dwrite) fn is_mark(table: &[u8], glyph: u16) -> Option<bool> {
    const MARK: u16 = 3;
    if Part(table).word(4)? == 0 {
        return Some(false);
    }
    let classes = Part(table).follow(4)?;
    if classes.word(0)? == 1 {
        let Some(index) = glyph.checked_sub(classes.word(2)?) else { return Some(false) };
        return Some(index < classes.word(4)? && classes.nth(6, usize::from(index))? == MARK);
    }
    for range in 0..usize::from(classes.word(2)?) {
        let part = classes.at(range.checked_mul(6)?.checked_add(4)?)?;
        if (part.word(0)?..=part.word(2)?).contains(&glyph) {
            return Some(part.word(4)? == MARK);
        }
    }
    Some(false)
}
