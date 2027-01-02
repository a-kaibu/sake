//! 取り込みのうち、束縛で書き換わる欄。
//!
//! 記述子の TimeDateStamp と ForwarderChain、そして取り込み先の番地の表。表は IAT のディレクトリがあればその範囲で、
//! 無ければ記述子ごとの FirstThunk から、OriginalFirstThunk の列の長さ (終わりの 0 を含む) の分。

use super::Cut;
use super::headers::{ADDRESS_TABLE, Headers, IMPORT};

/// 記述子のバイト数。
const DESCRIPTOR: u64 = 20;

/// 番地 `rva` を読める位置。中身が写像の外に出る節は読めない。
fn readable(image: &Headers<'_>, rva: u32) -> Option<u64> {
    let section = image.section_of(rva)?;
    let end = u64::from(section.raw).saturating_add(u64::from(section.raw_size));
    (end <= image.bound()).then_some(())?;
    image.mapped(rva).map(u64::from)
}

/// 位置 `thunk` の列の、終わりの 0 を含む項目の数。終わりが無ければ `None`。
fn entries(image: &Headers<'_>, mut thunk: u64) -> Option<u64> {
    let width = u64::from(image.pointers.size());
    let mut counted: u64 = 1;
    while image.word(thunk) != 0 || (image.pointers.is_wide() && image.word(thunk.saturating_add(4)) != 0) {
        thunk = thunk.saturating_add(width);
        counted = counted.saturating_add(1);
        if thunk >= image.bound() {
            return None;
        }
    }
    Some(counted)
}

/// 取り込みの抜く範囲。像が受けられなければ `None`。
pub(super) fn cuts(image: &Headers<'_>) -> Option<Vec<Cut>> {
    let mut out = Vec::new();
    let directory = image.directory(IMPORT);
    if image.count() <= IMPORT || directory.rva == 0 || directory.size == 0 {
        return Some(out);
    }
    let mut descriptor = u64::from(image.entry(directory.rva)?);
    if let Some(section) = image.section_of(directory.rva) {
        (u64::from(section.raw).saturating_add(u64::from(section.raw_size)) <= image.bound()).then_some(())?;
    }
    let table = image.directory(ADDRESS_TABLE);
    let listed = (image.count() > ADDRESS_TABLE && table.rva != 0).then(|| image.entry(table.rva)).flatten();
    if let Some(start) = listed {
        out.push(Cut::wrapping(start, table.size));
    }
    let width = u64::from(image.pointers.size());
    loop {
        if descriptor >= image.bound() {
            return None;
        }
        let lookup = image.word(descriptor);
        if lookup == 0 {
            return Some(out);
        }
        out.push(Cut { start: descriptor.saturating_add(4), end: descriptor.saturating_add(12) });
        let thunk = readable(image, lookup)?;
        // IAT のディレクトリがあれば、列は番地が読めることだけを見て、数えない。
        if listed.is_none()
            && let Some(first) = image.mapped(image.word(descriptor.saturating_add(16)))
        {
            let start = u64::from(first);
            out.push(Cut { start, end: start.saturating_add(entries(image, thunk)?.saturating_mul(width)) });
        }
        descriptor = descriptor.saturating_add(DESCRIPTOR);
    }
}
