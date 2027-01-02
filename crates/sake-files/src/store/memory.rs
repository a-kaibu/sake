//! メモリの中だけの置き場所。

use sake_num::{Absent, len64, OrAbsent as _};
use sake_ordered::BTreeMap;
use std::ops::Range;

use crate::at_most;

use super::{ContentId, PAGE, PAGE_LEN, Side, Space, Store, StoreError};

/// 一つの塊。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Page([u8; PAGE_LEN]);

/// 位置の、塊の番号と、塊の中の場所。
///
/// # 契約
/// - 後: 番号に塊の大きさを掛け、場所を足すと `at`。場所は塊の大きさより小さい @kani(a_position_is_a_page_and_a_place_in_it)
pub(crate) fn split(at: u64) -> (u64, usize) {
    let [low, high, ..] = at.to_le_bytes();
    (at / PAGE, usize::from(u16::from_le_bytes([low, high & 15])))
}

/// 一つの内容。書いた塊と、取っておいた塊 (`None`) だけを持つ。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Content {
    size: u64,
    pages: BTreeMap<u64, Option<Box<Page>>>,
}

/// 0 で埋めた塊。
pub(super) fn blank() -> Box<Page> {
    Box::new(Page([0; PAGE_LEN]))
}

/// メモリの上の置き場所。塊を、全ての内容を合わせて `limit` バイトまで置く。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InMemory {
    files: BTreeMap<ContentId, Content>,
    /// 後いくつ塊を置けるか。
    left: u64,
    /// 置ける塊の数。
    pages: u64,
}

impl InMemory {
    /// 空の置き場所。
    ///
    /// # 契約
    /// - 後: 内容は無く、合わせて `limit` バイトまで塊を置ける @test(contents_are_kept_as_written)
    #[must_use]
    pub const fn new(limit: u64) -> InMemory {
        InMemory { files: BTreeMap::new(), left: limit / PAGE, pages: limit / PAGE }
    }

    /// 内容の数。
    ///
    /// # 契約
    /// - 後: 作って、まだ捨てていない内容の数 @test(contents_are_kept_as_written)
    #[must_use]
    pub fn count(&self) -> usize {
        self.files.len()
    }
}

impl Store for InMemory {
    fn space(&self) -> Space {
        Space { total: self.pages.saturating_mul(PAGE), free: self.left.saturating_mul(PAGE) }
    }
    #[flux_rs::spec(fn(&mut Self, ContentId) -> Result<(), StoreError>)]
    fn create(&mut self, file: ContentId) -> Result<(), StoreError> {
        self.files.insert(file, Content::default());
        Ok(())
    }
    fn size(&self, file: ContentId) -> Result<u64, StoreError> {
        Ok(self.files.get(&file).ok_or(StoreError::Failed)?.size)
    }
    #[flux_rs::spec(fn(&mut Self, ContentId, u64, &mut [u8]) -> Result<usize, StoreError>)]
    fn read(&mut self, file: ContentId, at: u64, out: &mut [u8]) -> Result<usize, StoreError> {
        let content = self.files.get(&file).ok_or(StoreError::Failed)?;
        let rest = content.size.saturating_sub(at);
        let count = if len64(out.len()) <= rest { out.len() } else { usize::try_from(rest).map_err(|_| StoreError::Failed)? };
        let mut out = out.get_mut(..count).ok_or(StoreError::Failed)?;
        let (mut page, mut from) = split(at);
        while !out.is_empty() {
            let len = PAGE_LEN.saturating_sub(from).min(out.len());
            let Some((piece, rest)) = out.split_at_mut_checked(len) else { break };
            match content.pages.get(&page).and_then(Option::as_ref).and_then(|page| page.0.get(from..from.saturating_add(len))) {
                Some(kept) => piece.copy_from_slice(kept),
                None => piece.fill(0),
            }
            (out, page, from) = (rest, page.saturating_add(1), 0);
        }
        Ok(count)
    }
    #[flux_rs::spec(fn(&mut Self, ContentId, u64, &[u8]) -> Result<(), StoreError>)]
    fn write(&mut self, file: ContentId, at: u64, data: &[u8]) -> Result<(), StoreError> {
        let Some(last) = len64(data.len()).checked_sub(1) else { return Ok(()) };
        let last = at.checked_add(last).ok_or(StoreError::Full)?;
        let content = self.files.get_mut(&file).ok_or(StoreError::Failed)?;
        let (mut page, mut from) = split(at);
        let span = (last / PAGE).saturating_sub(page).saturating_add(1);
        let kept = len64(content.pages.range(page..=last / PAGE).count());
        self.left = self.left.checked_sub(span.saturating_sub(kept)).ok_or(StoreError::Full)?;
        let mut data = data;
        while !data.is_empty() {
            let len = PAGE_LEN.saturating_sub(from).min(data.len());
            let Some((piece, rest)) = data.split_at_checked(len) else { break };
            let place = content.pages.entry(page).or_default().get_or_insert_with(blank);
            let (_, place) = place.0.split_at_mut_checked(from).ok_or(StoreError::Failed)?;
            let (place, _) = place.split_at_mut_checked(len).ok_or(StoreError::Failed)?;
            place.copy_from_slice(piece);
            (data, page, from) = (rest, page.saturating_add(1), 0);
        }
        content.size = content.size.max(last.saturating_add(1));
        Ok(())
    }
    #[flux_rs::spec(fn(&mut Self, ContentId, u64) -> Result<(), StoreError>)]
    fn resize(&mut self, file: ContentId, size: u64) -> Result<(), StoreError> {
        let content = self.files.get_mut(&file).ok_or(StoreError::Failed)?;
        // (長さが同じでも、終わりより先に取っておいた塊は手放す。Linux の ftruncate と同じ)
        if size <= content.size {
            let (page, from) = split(size);
            let beyond = content.pages.split_off(&if from == 0 { page } else { page.saturating_add(1) });
            self.left = self.left.saturating_add(len64(beyond.len()));
            if from != 0
                && let Some(page) = content.pages.get_mut(&page).and_then(Option::as_mut)
            {
                let (_, rest) = page.0.split_at_mut_checked(from).ok_or(StoreError::Failed)?;
                rest.fill(0);
            }
        }
        content.size = size;
        Ok(())
    }
    #[flux_rs::spec(fn(&mut Self, ContentId, Range<u64>, bool) -> Result<(), StoreError>)]
    fn reserve(&mut self, file: ContentId, Range { start: at, end }: Range<u64>, grow: bool) -> Result<(), StoreError> {
        let content = self.files.get_mut(&file).ok_or(StoreError::Failed)?;
        let Some(last) = end.checked_sub(1).filter(|last| *last >= at) else { return Ok(()) };
        let (mut page, last) = (at / PAGE, last / PAGE);
        let span = last.saturating_sub(page).saturating_add(1);
        let kept = len64(content.pages.range(page..=last).count());
        self.left = self.left.checked_sub(span.saturating_sub(kept)).ok_or(StoreError::Full)?;
        while page <= last {
            let held = content.pages.contains_key(&page);
            let place = content.pages.entry(page).or_default();
            if held {
                place.get_or_insert_with(blank);
            }
            page = page.saturating_add(1);
        }
        if grow {
            content.size = content.size.max(end);
        }
        Ok(())
    }
    #[flux_rs::spec(fn(&mut Self, ContentId, Range<u64>) -> Result<(), StoreError>)]
    fn punch(&mut self, file: ContentId, Range { start: at, end }: Range<u64>) -> Result<(), StoreError> {
        let content = self.files.get_mut(&file).ok_or(StoreError::Failed)?;
        if at >= end {
            return Ok(());
        }
        let (first, last) = (at.div_ceil(PAGE), end / PAGE);
        if first < last {
            let mut beyond = content.pages.split_off(&first);
            let mut after = beyond.split_off(&last);
            content.pages.append(&mut after);
            self.left = self.left.saturating_add(len64(beyond.len()));
        }
        // (両端の、一部だけが入る塊は、置いたまま中を 0 にする)
        for page in [at / PAGE, end / PAGE] {
            let start = page.saturating_mul(PAGE);
            if let Some(place) = content.pages.get_mut(&page).and_then(Option::as_mut) {
                let from = at_most(at.saturating_sub(start), PAGE_LEN);
                let to = at_most(end.saturating_sub(start), PAGE_LEN);
                place.0.get_mut(from..to).absent_default(Absent::PastEnd).fill(0);
            }
        }
        Ok(())
    }
    fn held(&self, file: ContentId) -> Result<u64, StoreError> {
        Ok(len64(self.files.get(&file).ok_or(StoreError::Failed)?.pages.len()).saturating_mul(PAGE))
    }
    fn next(&self, file: ContentId, at: u64, side: Side) -> Result<Option<u64>, StoreError> {
        let content = self.files.get(&file).ok_or(StoreError::Failed)?;
        let mut page = at / PAGE;
        // (取っておいただけの塊は、置いてある所に数えない)
        let mut written = None;
        for (kept, place) in content.pages.range(page..) {
            match side {
                Side::Data if place.is_some() => {
                    written = Some(*kept);
                    break;
                }
                Side::Data => {}
                Side::Gap if *kept == page && place.is_some() => page = page.saturating_add(1),
                Side::Gap => break,
            }
        }
        let page = match side {
            Side::Data => written,
            Side::Gap => Some(page),
        };
        Ok(page.map(|page| page.saturating_mul(PAGE).max(at)).filter(|at| *at < content.size))
    }
    #[flux_rs::spec(fn(&mut Self, ContentId) -> Result<(), StoreError>)]
    fn remove(&mut self, file: ContentId) -> Result<(), StoreError> {
        let content = self.files.remove(&file).ok_or(StoreError::Failed)?;
        self.left = self.left.saturating_add(len64(content.pages.len()));
        Ok(())
    }
}
