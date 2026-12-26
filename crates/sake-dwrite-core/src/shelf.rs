//! 一つの区画に置いてゲストへ渡す、互いを指す中身の並び (DWRITE_GLYPH_RUN と、その中の並び)。

use sake_save::Save;

/// `count` 個の `each` バイトの要素の大きさ。ホストの番地の大きさに収まらなければ `None`。
///
/// # 契約
/// - 後: 積 @test(the_size_is_the_product)
#[must_use]
pub fn bytes(count: u32, each: usize) -> Option<usize> {
    usize::try_from(count).ok()?.checked_mul(each)
}

/// 区画の中の位置。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Place(#[save(1)] u32);

impl Place {
    /// 番地 `base` に置いた区画の中の番地 @kani(dwrite_draw_shelf)
    #[must_use]
    pub const fn based(self, base: u32) -> u32 {
        base.wrapping_add(self.0)
    }

    /// ここに置いた 16 ビットの単位の並びの、`count` 番目の単位の位置。32 ビットに収まらなければ `None`。
    #[must_use]
    pub fn unit(self, count: usize) -> Option<Place> {
        u32::try_from(count).ok()?.checked_mul(2)?.checked_add(self.0).map(Place)
    }
}

/// 中身の一語。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Word {
    /// 値。
    Value(u32),
    /// 同じ区画の中の、この位置の番地。
    Place(Place),
}

/// 番地の決まる前の区画の中身。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Shelf {
    /// 中身。4 バイトの境に並ぶ語。
    words: Vec<Word>,
}

impl Shelf {
    /// 区画の大きさ (バイト)。次に置く中身の位置と同じ。32 ビットに収まらなければ `None`。
    #[must_use]
    pub fn size(&self) -> Option<u32> {
        u32::try_from(self.words.len()).ok()?.checked_mul(4)
    }

    /// 語の並び `words` を置いた位置。32 ビットに収まらなければ `None` @test(places_follow_the_base)
    pub fn put(&mut self, words: &[Word]) -> Option<Place> {
        let at = self.size()?;
        self.words.extend_from_slice(words);
        Some(Place(at))
    }

    /// 16 ビットの単位の並び `units` を置いた位置。後ろは 4 バイトの境まで 0。32 ビットに収まらなければ `None` @test(places_follow_the_base)
    pub fn put_units(&mut self, units: &[u16]) -> Option<Place> {
        let at = self.size()?;
        let (pairs, last) = units.as_chunks::<2>();
        for [low, high] in pairs {
            self.words.push(Word::Value(u32::from(*low) | u32::from(*high) << 16));
        }
        self.words.extend(last.iter().map(|unit| Word::Value(u32::from(*unit))));
        Some(Place(at))
    }

    /// 番地 `base` に置く区画の中身 @test(places_follow_the_base)
    #[must_use]
    pub fn based(&self, base: u32) -> Vec<u8> {
        let word = |word: &Word| match *word {
            Word::Value(value) => value,
            Word::Place(place) => place.based(base),
        };
        self.words.iter().flat_map(|own| word(own).to_le_bytes()).collect()
    }
}

#[cfg(test)]
mod tests;
