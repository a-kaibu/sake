//! `__unwind_info` (compact unwind) の表。番地 (像の始めからの距離) を含む関数の符号を探す。形は Apple の
//! `mach-o/compact_unwind_encoding.h` の述べるもの。

/// 表が壊れている。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Malformed;

/// 一つの関数の項。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Entry {
    /// 関数の始まり (像の始めから)。
    pub start: u32,
    /// 次の関数の始まり (像の始めから)。
    pub end: u32,
    /// 巻き戻しの符号。
    pub encoding: u32,
    /// LSDA (像の始めから)。無ければ `None`。
    pub lsda: Option<u32>,
    /// personality の番地を持つ語 (像の始めから)。無ければ `None`。
    pub personality: Option<u32>,
}

/// LSDA がある印。
const HAS_LSDA: u32 = 0x4000_0000;
/// 二段目の頁の種類。
const REGULAR: u32 = 2;
const COMPRESSED: u32 = 3;

fn word(data: &[u8], at: usize) -> Result<u32, Malformed> {
    data.get(at..).and_then(<[u8]>::first_chunk).map(|bytes| u32::from_le_bytes(*bytes)).ok_or(Malformed)
}

fn half(data: &[u8], at: usize) -> Result<u16, Malformed> {
    data.get(at..).and_then(<[u8]>::first_chunk).map(|bytes| u16::from_le_bytes(*bytes)).ok_or(Malformed)
}

fn size(value: impl Into<u32>) -> Result<usize, Malformed> {
    usize::try_from(value.into()).map_err(|_| Malformed)
}

/// `index` 番目の、`size` バイトの項の番地。
const fn nth(start: usize, index: usize, size: usize) -> usize {
    start.saturating_add(index.saturating_mul(size))
}

/// 昇順の `count` 個のうち、鍵が `target` 以下の最後のもの。
fn last_at_most<F: Fn(usize) -> Result<u32, Malformed>>(count: usize, target: u32, key: F) -> Result<Option<usize>, Malformed> {
    let (mut low, mut high) = (0, count);
    while low < high {
        let middle = low.midpoint(high);
        if key(middle)? <= target {
            low = middle.saturating_add(1);
        } else {
            high = middle;
        }
    }
    Ok(low.checked_sub(1))
}

/// `index` の次の鍵。`index` が最後なら `None`。
fn following<F: Fn(usize) -> Result<u32, Malformed>>(count: usize, index: usize, key: F) -> Result<Option<u32>, Malformed> {
    let next = index.saturating_add(1);
    if next < count { key(next).map(Some) } else { Ok(None) }
}

/// 二段目の頁で見つけた関数。
struct Found {
    start: u32,
    next: Option<u32>,
    encoding: u32,
}

/// 二段目の頁。
struct Page {
    at: usize,
    /// 圧縮した頁の関数の番地の基準。
    base: u32,
    /// 表の共通の符号の場所と数。
    common: (usize, usize),
}

impl Page {
    fn find(&self, data: &[u8], offset: u32) -> Result<Option<Found>, Malformed> {
        let entries = self.at.saturating_add(usize::from(half(data, self.at.saturating_add(4))?));
        let count = usize::from(half(data, self.at.saturating_add(6))?);
        match word(data, self.at)? {
            REGULAR => {
                let start = |index| word(data, nth(entries, index, 8));
                let Some(index) = last_at_most(count, offset, start)? else { return Ok(None) };
                let next = following(count, index, start)?;
                Ok(Some(Found { start: start(index)?, next, encoding: word(data, nth(entries, index, 8).saturating_add(4))? }))
            }
            COMPRESSED => {
                let entry = |index| word(data, nth(entries, index, 4));
                let start = |index| entry(index).map(|value| self.base.saturating_add(value & 0x00FF_FFFF));
                let Some(index) = last_at_most(count, offset, start)? else { return Ok(None) };
                let next = following(count, index, start)?;
                let which = size(entry(index)? >> 24)?;
                let (common, commons) = self.common;
                let encoding = if which < commons {
                    word(data, nth(common, which, 4))?
                } else {
                    let own = self.at.saturating_add(usize::from(half(data, self.at.saturating_add(8))?));
                    let which = which.saturating_sub(commons);
                    if which >= usize::from(half(data, self.at.saturating_add(10))?) {
                        return Err(Malformed);
                    }
                    word(data, nth(own, which, 4))?
                };
                Ok(Some(Found { start: start(index)?, next, encoding }))
            }
            _ => Err(Malformed),
        }
    }
}

/// `__unwind_info` の中身 `data` から、像の始めから `offset` の番地を含む関数を探す。表の外なら `None`。
///
/// # 契約
/// - 拒む: 版が違うか、表の外を指せば `Malformed`
/// - 後: 番地を含む関数の符号・LSDA・personality @test(functions_are_found_as_by_another_reader)
pub fn find(data: &[u8], offset: u32) -> Result<Option<Entry>, Malformed> {
    if word(data, 0)? != 1 {
        return Err(Malformed);
    }
    let common = (size(word(data, 4)?)?, size(word(data, 8)?)?);
    let (personalities, personality_count) = (size(word(data, 12)?)?, word(data, 16)?);
    let (index, count) = (size(word(data, 20)?)?, size(word(data, 24)?)?);
    // (最後の項は表の終わりの番地だけを持つ)
    let Some(pages) = count.checked_sub(1) else { return Ok(None) };
    let first = |at| word(data, nth(index, at, 12));
    let Some(at) = last_at_most(pages, offset, first)? else { return Ok(None) };
    if offset >= first(pages)? {
        return Ok(None);
    }
    let entry = nth(index, at, 12);
    let page = size(word(data, entry.saturating_add(4))?)?;
    if page == 0 {
        return Ok(None);
    }
    let Some(found) = (Page { at: page, base: first(at)?, common }).find(data, offset)? else { return Ok(None) };
    let end = match found.next {
        Some(next) => next,
        None => first(at.saturating_add(1))?,
    };
    let lsda = if found.encoding & HAS_LSDA == 0 {
        None
    } else {
        let from = size(word(data, entry.saturating_add(8))?)?;
        let to = size(word(data, entry.saturating_add(20))?)?;
        let total = to.checked_sub(from).ok_or(Malformed)? / 8;
        let key = |at| word(data, nth(from, at, 8));
        let at = last_at_most(total, found.start, key)?.ok_or(Malformed)?;
        if key(at)? != found.start {
            return Err(Malformed);
        }
        Some(word(data, nth(from, at, 8).saturating_add(4))?)
    };
    let which = (found.encoding >> 28) & 3;
    let personality = match which.checked_sub(1) {
        None => None,
        Some(which) if which < personality_count => Some(word(data, nth(personalities, size(which)?, 4))?),
        Some(_) => return Err(Malformed),
    };
    Ok(Some(Entry { start: found.start, end, encoding: found.encoding, lsda, personality }))
}

#[cfg(test)]
mod tests;
