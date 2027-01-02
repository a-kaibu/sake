//! 試験の模型が使う、番地からバイトへの表。

use std::ops::Range;

use sake_ordered::BTreeMap;

/// ひとまとまりに置くバイトの数。
const PAGE: usize = 256;

/// 続く [`PAGE`] バイトと、そのうち在るもの。
#[derive(Clone, Debug, PartialEq, Eq)]
struct Page {
    bytes: [Option<u8>; PAGE],
    /// 在るバイトの数。0 のものは置かない。
    held: usize,
}

/// 番地からバイトへの表。無い番地は触れられない。
///
/// 一つずつのバイトを [`BTreeMap`] に持つのと同じに答え、近い番地をまとめて置くので、広い範囲も速く作れる。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Cells {
    pages: BTreeMap<u32, Box<Page>>,
}

/// 番地 `at` のまとまりの番号と、その中の位置。
fn split(at: u32) -> (u32, usize) {
    let [low, ..] = at.to_le_bytes();
    (at >> 8, usize::from(low))
}

impl Cells {
    /// 何も無い表。
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// `range` の番地の全てが `byte` の表。
    ///
    /// # 契約
    /// - 後: 一つずつ [`Cells::insert`] したものと同じ @test(sake-winapi guest::cells::tests::a_filled_range_is_every_byte_of_it)
    #[must_use]
    pub fn filled(range: Range<u32>, byte: u8) -> Self {
        let mut made = Self::default();
        let (last, rest) = split(range.end);
        for page in split(range.start).0..=last {
            let from = if page == split(range.start).0 { split(range.start).1 } else { 0 };
            let to = if page == last { rest } else { PAGE };
            let mut bytes = [None; PAGE];
            let Some(held) = bytes.get_mut(from..to) else { continue };
            held.fill(Some(byte));
            let held = held.len();
            if held != 0 {
                made.pages.insert(page, Box::new(Page { bytes, held }));
            }
        }
        made
    }

    /// 番地 `at` のバイト。
    ///
    /// # 契約
    /// - 後: 番地ごとの表と同じ @test(sake-winapi guest::cells::tests::cells_answer_as_a_map_of_bytes)
    #[must_use]
    pub fn get(&self, at: &u32) -> Option<&u8> {
        let (page, place) = split(*at);
        self.pages.get(&page)?.bytes.get(place)?.as_ref()
    }

    /// 番地 `at` のバイトを書き換える所。
    pub fn get_mut(&mut self, at: &u32) -> Option<&mut u8> {
        let (page, place) = split(*at);
        self.pages.get_mut(&page)?.bytes.get_mut(place)?.as_mut()
    }

    /// 番地 `at` があるか。
    #[must_use]
    pub fn contains_key(&self, at: &u32) -> bool {
        self.get(at).is_some()
    }

    /// 番地 `at` を `byte` にする。答えは前のバイト。
    pub fn insert(&mut self, at: u32, byte: u8) -> Option<u8> {
        let (page, place) = split(at);
        let page = self.pages.entry(page).or_insert_with(|| Box::new(Page { bytes: [None; PAGE], held: 0 }));
        let old = page.bytes.get_mut(place)?.replace(byte);
        page.held = page.held.saturating_add(usize::from(old.is_none()));
        old
    }

    /// 番地 `at` を無くす。答えは前のバイト。
    pub fn remove(&mut self, at: &u32) -> Option<u8> {
        let (number, place) = split(*at);
        let page = self.pages.get_mut(&number)?;
        let old = page.bytes.get_mut(place)?.take()?;
        page.held = page.held.saturating_sub(1);
        if page.held == 0 {
            self.pages.remove(&number);
        }
        Some(old)
    }

    /// 在る番地とバイトを、番地の順に。
    #[must_use]
    pub fn listed(&self) -> Vec<(u32, u8)> {
        let mut listed = Vec::with_capacity(self.len());
        for (page, held) in &self.pages {
            let first = *page << 8;
            for (at, byte) in (first..=first | 0xFF).zip(&held.bytes) {
                if let Some(byte) = byte {
                    listed.push((at, *byte));
                }
            }
        }
        listed
    }

    /// 在る番地の数。
    #[must_use]
    pub fn len(&self) -> usize {
        self.pages.values().map(|page| page.held).sum()
    }

    /// 一つも無いか。
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.pages.is_empty()
    }

    /// 全て無くす。
    pub fn clear(&mut self) {
        self.pages.clear();
    }
}

impl Extend<(u32, u8)> for Cells {
    fn extend<I: IntoIterator<Item = (u32, u8)>>(&mut self, cells: I) {
        for (at, byte) in cells {
            self.insert(at, byte);
        }
    }
}

impl FromIterator<(u32, u8)> for Cells {
    fn from_iter<I: IntoIterator<Item = (u32, u8)>>(cells: I) -> Self {
        let mut made = Self::default();
        made.extend(cells);
        made
    }
}

impl<const N: usize> From<[(u32, u8); N]> for Cells {
    fn from(cells: [(u32, u8); N]) -> Self {
        cells.into_iter().collect()
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;
    use sake_ordered::BTreeMap;

    use super::Cells;

    /// 近い番地と、まとまりの境と、番地の端。
    fn place() -> impl Strategy<Value = u32> {
        prop_oneof![0xF0_u32..0x110, 0x1_0000_u32..0x1_0004, u32::MAX - 3..=u32::MAX]
    }

    proptest! {
        #[test]
        fn a_filled_range_is_every_byte_of_it(from in 0_u32..0x300, len in 0_u32..0x500, byte: u8) {
            let range = from..from.wrapping_add(len);
            prop_assert_eq!(Cells::filled(range.clone(), byte), range.map(|at| (at, byte)).collect::<Cells>());
        }

        #[test]
        fn cells_answer_as_a_map_of_bytes(steps in prop::collection::vec((place(), prop::option::of(any::<u8>())), 0..80)) {
            let (mut cells, mut map) = (Cells::new(), BTreeMap::new());
            for (at, byte) in steps {
                if let Some(byte) = byte {
                    prop_assert_eq!(cells.insert(at, byte), map.insert(at, byte));
                } else {
                    prop_assert_eq!(cells.remove(&at), map.remove(&at));
                }
                prop_assert_eq!(cells.get(&at), map.get(&at));
                prop_assert_eq!((cells.len(), cells.is_empty()), (map.len(), map.is_empty()));
            }
            prop_assert_eq!(cells.listed(), map.iter().map(|(at, byte)| (*at, *byte)).collect::<Vec<_>>());
            prop_assert_eq!(map.iter().map(|(at, byte)| (*at, *byte)).collect::<Cells>(), cells);
        }
    }
}
