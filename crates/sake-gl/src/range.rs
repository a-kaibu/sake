//! glDrawRangeElementsWIN の番号の範囲 (guest/wglext.golden で測った)。

use super::error::GlError;

#[cfg(test)]
mod tests;

/// 使う番号の範囲 (両端を含む)。
#[derive(Clone, Copy, Debug)]
pub struct IndexRange {
    /// 最も小さい番号。
    pub start: u32,
    /// 最も大きい番号。
    pub end: u32,
}

impl IndexRange {
    /// 範囲の向きを確かめる。
    ///
    /// # 契約
    /// - 拒む: 終わりが始めより小さければ GL_INVALID_VALUE
    /// - 後: 同じ範囲 @test(a_range_holds_the_numbers_between_its_ends)
    ///
    /// # Errors
    ///
    /// 終わりが始めより小さい。
    pub const fn ordered(self) -> Result<IndexRange, GlError> {
        if self.end < self.start { Err(GlError::InvalidValue) } else { Ok(self) }
    }

    /// 番号 `picks` が全て範囲の中か。
    ///
    /// # 契約
    /// - 後: 一つも外が無ければ真 @test(a_range_holds_the_numbers_between_its_ends)
    #[must_use]
    pub fn holds(self, picks: &[u32]) -> bool {
        picks.iter().all(|pick| (self.start..=self.end).contains(pick))
    }
}
