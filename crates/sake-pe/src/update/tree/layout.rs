//! 資源の木を並べる場所の決め方と、書き方。

use super::*;

/// 位置の上位ビット (名前が文字列、指し先がディレクトリ)。
pub(super) const HIGH: u32 = 0x8000_0000;

/// ディレクトリの頭のバイト数。
const HEADER: usize = 16;

/// ディレクトリの項目のバイト数。
const ENTRY: usize = 8;

/// 葉のバイト数。
const LEAF: usize = 16;

/// ディレクトリの大きさ。
fn size_of_directory(entries: usize) -> Option<usize> {
    entries.checked_mul(ENTRY)?.checked_add(HEADER)
}

/// 各部の位置。
pub(super) struct Layout {
    /// 種類ごとのディレクトリの位置。
    pub(super) kind_directories: Vec<u32>,
    /// 種類ごとの、最初の名前の通し番号。
    pub(super) first_name: Vec<usize>,
    /// (種類、名前) ごとのディレクトリの位置。
    pub(super) name_directories: Vec<u32>,
    /// 最初の葉の位置。
    leaves: u32,
    /// 種類ごとの、文字列の種類の名前の位置 (番号の種類は `None`)。
    pub(super) kind_strings: Vec<Option<u32>>,
    /// (種類、名前) ごとの、文字列の名前の位置 (番号の名前は `None`)。
    pub(super) name_strings: Vec<Option<u32>>,
    /// 最初の内容の位置。
    pub(super) data: u32,
}

impl Layout {
    pub(super) fn of(kinds: &[(&Key, &Names)], names: &[Vec<(&Key, &Languages)>]) -> Option<Layout> {
        let mut at = size_of_directory(kinds.len())?;
        let mut kind_directories = Vec::new();
        let mut first_name = Vec::new();
        let mut count = 0usize;
        for entries in names {
            kind_directories.push(u32::try_from(at).ok()?);
            first_name.push(count);
            count = count.checked_add(entries.len())?;
            at = at.checked_add(size_of_directory(entries.len())?)?;
        }
        let mut name_directories = Vec::new();
        let mut leaf_count = 0usize;
        for entries in names {
            for (_, languages) in entries {
                name_directories.push(u32::try_from(at).ok()?);
                leaf_count = leaf_count.checked_add(languages.len())?;
                at = at.checked_add(size_of_directory(languages.len())?)?;
            }
        }
        let leaves = u32::try_from(at).ok()?;
        at = at.checked_add(leaf_count.checked_mul(LEAF)?)?;
        let mut kind_strings = Vec::new();
        let mut name_strings = Vec::new();
        for ((kind, _), entries) in kinds.iter().zip(names) {
            kind_strings.push(match kind {
                Key::Name(units) => Some(place(&mut at, units)?),
                Key::Id(_) => None,
            });
            for (name, _) in entries {
                name_strings.push(match name {
                    Key::Name(units) => Some(place(&mut at, units)?),
                    Key::Id(_) => None,
                });
            }
        }
        let data = u32::try_from(at.checked_next_multiple_of(4)?).ok()?;
        Some(Layout { kind_directories, first_name, name_directories, leaves, kind_strings, name_strings, data })
    }

    pub(super) fn leaf(&self, index: usize) -> Option<u32> {
        self.leaves.checked_add(u32::try_from(index.checked_mul(LEAF)?).ok()?)
    }
}

pub(super) fn word(out: &mut Vec<u8>, value: u32) {
    out.extend_from_slice(&value.to_le_bytes());
}

/// ディレクトリの頭 (Characteristics と TimeDateStamp は 0、版は 4.0)。
pub(super) fn header(out: &mut Vec<u8>, named: u16, ids: u16) {
    word(out, 0);
    word(out, 0);
    out.extend_from_slice(&4u16.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&named.to_le_bytes());
    out.extend_from_slice(&ids.to_le_bytes());
}

/// 名前の文字列を `at` に置き、次の位置へ進む。置いた位置を返す。
fn place(at: &mut usize, units: &[u16]) -> Option<u32> {
    let here = u32::try_from(*at).ok()?;
    *at = at.checked_add(units.len().checked_mul(2)?.checked_add(2)?)?;
    Some(here)
}

/// ディレクトリの一つの項目の指し先。
pub(super) struct Item {
    /// 文字列の名前の位置。
    pub(super) string: Option<u32>,
    /// 次の段のディレクトリか葉の位置と印。
    pub(super) target: u32,
}

/// 名前か番号の項目のディレクトリ。`item` は項目の通し番号の指し先。
pub(super) fn directory<V>(out: &mut Vec<u8>, entries: &[(&Key, V)], item: impl Fn(usize) -> Option<Item>) -> Option<()> {
    let mut named = 0usize;
    for (key, _) in entries {
        if matches!(key, Key::Name(_)) {
            named = named.checked_add(1)?;
        }
    }
    header(out, u16::try_from(named).ok()?, u16::try_from(entries.len().checked_sub(named)?).ok()?);
    for (index, (key, _)) in entries.iter().enumerate() {
        let item = item(index)?;
        let name = match key {
            Key::Id(id) => u32::from(*id),
            Key::Name(_) => HIGH | item.string?,
        };
        word(out, name);
        word(out, item.target);
    }
    Some(())
}

/// `IMAGE_RESOURCE_DIR_STRING_U`。番号には無い。
pub(super) fn string(out: &mut Vec<u8>, key: &Key) -> Option<()> {
    if let Key::Name(units) = key {
        out.extend_from_slice(&u16::try_from(units.len()).ok()?.to_le_bytes());
        for unit in units {
            out.extend_from_slice(&unit.to_le_bytes());
        }
    }
    Some(())
}
