//! SHFILEOPSTRUCT の欄の位置と、FOF_WANTMAPPINGHANDLE で返す名前の対応表の並び。

use sake_num::{Absent, OrAbsent as _, len32};
use sake_winapi::word::Word;

/// SHFILEOPSTRUCT の欄の位置。32 ビットは詰めて並び、64 ビットは番地の幅に揃う。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Layout {
    /// 読む大きさ (fFlags の終わりまでより後ろの欄を含む)。
    pub size: usize,
    /// wFunc の位置。
    pub function: usize,
    /// pFrom の位置。
    pub from: usize,
    /// pTo の位置。
    pub to: usize,
    /// fFlags の位置。
    pub flags: usize,
    /// fAnyOperationsAborted の位置。
    pub aborted: u32,
    /// hNameMappings の位置。
    pub mappings: u32,
}

impl Layout {
    /// 番地 `base` の構造体の、fAnyOperationsAborted と hNameMappings の番地。
    #[must_use]
    pub const fn written(self, base: u32) -> [u32; 2] {
        [base.wrapping_add(self.aborted), base.wrapping_add(self.mappings)]
    }
}

/// 幅 `word` の SHFILEOPSTRUCT の欄の位置。
#[must_use]
pub const fn layout(word: Word) -> Layout {
    match word {
        Word::Narrow => Layout { size: 30, function: 4, from: 8, to: 12, flags: 16, aborted: 18, mappings: 22 },
        Word::Wide => Layout { size: 56, function: 8, from: 16, to: 24, flags: 32, aborted: 36, mappings: 40 },
    }
}

/// 構造体の `at` の 4 バイトの欄。欄が中身の後ろにあれば 0。
#[must_use]
pub fn field(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(bytes.get(at..).and_then(<[u8]>::first_chunk).copied().absent(Absent::PastEnd, [0; 4]))
}

/// 構造体の `at` の番地の欄。4 GiB を超える番地は、読めない番地 (すべて 1) にする。
#[must_use]
pub fn pointer(bytes: &[u8], at: usize, word: Word) -> u32 {
    match word {
        Word::Narrow => field(bytes, at),
        Word::Wide if field(bytes, at.saturating_add(4)) == 0 => field(bytes, at),
        Word::Wide => u32::MAX,
    }
}

/// 名前を避けた一組の、UTF-16 の名前。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Renamed {
    /// 使うはずだった名前。
    pub old: Vec<u16>,
    /// 作った名前。
    pub new: Vec<u16>,
}

/// 対応表の見出し (組の数と組の並びの番地) と、組 (二つの名前の番地と長さ) の大きさ。
#[derive(Clone, Copy)]
struct Table {
    header: u32,
    entry: u32,
}

const fn table(word: Word) -> Table {
    match word {
        Word::Narrow => Table { header: 8, entry: 16 },
        Word::Wide => Table { header: 16, entry: 24 },
    }
}

/// 名前とその終わりの 0 のバイト数。
fn name_bytes(name: &[u16]) -> u32 {
    len32(name.len().saturating_add(1).saturating_mul(2)).absent(Absent::OutOfRange, u32::MAX)
}

/// 対応表の一つのブロックの大きさ。
#[must_use]
pub fn mapping_size(word: Word, renamed: &[Renamed]) -> u32 {
    let table = table(word);
    renamed.iter().fold(table.header, |size, one| {
        size.saturating_add(table.entry).saturating_add(name_bytes(&one.old)).saturating_add(name_bytes(&one.new))
    })
}

/// 番地の欄。64 ビットは上の半分を 0 にする。
fn push_address(out: &mut Vec<u8>, word: Word, address: u32) {
    out.extend(address.to_le_bytes());
    if word == Word::Wide {
        out.extend([0; 4]);
    }
}

/// 番地 `base` のブロックに置く対応表のバイト: 見出し、組の並び、名前の順。
///
/// # 契約
/// - 後: 長さは [`mapping_size`]。名前は 0 で終わる UTF-16 で、長さの欄は終わりの 0 を数えない
#[must_use]
pub fn mapping_block(word: Word, base: u32, renamed: &[Renamed]) -> Vec<u8> {
    let table = table(word);
    let count = len32(renamed.len()).absent(Absent::OutOfRange, u32::MAX);
    let entries = base.wrapping_add(table.header);
    let mut out = count.to_le_bytes().to_vec();
    if word == Word::Wide {
        out.extend([0; 4]);
    }
    push_address(&mut out, word, entries);
    let mut at = entries.wrapping_add(table.entry.wrapping_mul(count));
    for one in renamed {
        for name in [&one.old, &one.new] {
            push_address(&mut out, word, at);
            at = at.wrapping_add(name_bytes(name));
        }
        for name in [&one.old, &one.new] {
            out.extend(len32(name.len()).absent(Absent::OutOfRange, u32::MAX).to_le_bytes());
        }
    }
    for one in renamed {
        for name in [&one.old, &one.new] {
            out.extend(name.iter().chain(&[0]).flat_map(|unit| unit.to_le_bytes()));
        }
    }
    out
}
