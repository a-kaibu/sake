//! 書き直す資源の表と、その `.rsrc` の節の形への組み立て (`UpdateResource`)。
//!
//! 組み立てる順は、根のディレクトリ、全ての種類のディレクトリ、全ての名前のディレクトリ、葉
//! (`IMAGE_RESOURCE_DATA_ENTRY`)、名前の文字列 (種類ごとに、種類の名前、その下の名前)、内容。内容は 4 バイトに揃え、
//! 揃える詰め物と節の残りは [`PADDING`] の先頭から繰り返す。規則は guest/upres.golden。

use sake_ordered::BTreeMap;
use sake_save::Save;

use crate::resources::Key;

/// 内容の後ろと節の残りを埋める文字の並び。
pub const PADDING: &[u8; 16] = b"PADDINGXXPADDING";

/// 資源の内容。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Leaf {
    /// 葉のコードページ。
    #[save(1)]
    pub codepage: u32,
    /// 内容のバイト。
    #[save(2)]
    pub data: Vec<u8>,
}

/// 資源の一つの指し方。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResourceId {
    /// 種類。
    pub kind: Key,
    /// 名前。
    pub name: Key,
    /// 言語。
    pub language: u16,
}

/// 言語ごとの内容。
type Languages = BTreeMap<u16, Leaf>;
/// 名前ごとの言語。
type Names = BTreeMap<Key, Languages>;

/// 種類、名前、言語の三段の資源の表。空の段は持たない。
#[derive(Clone, Debug, Default, PartialEq, Eq, Save)]
pub struct Tree {
    #[save(1)]
    kinds: BTreeMap<Key, Names>,
}

/// ディレクトリの項目の順 (文字列の項目が先で、番号の項目が後。それぞれは小さい順)。
fn ordered<V>(map: &BTreeMap<Key, V>) -> Vec<(&Key, &V)> {
    let mut entries = Vec::with_capacity(map.len());
    for (key, value) in map {
        if matches!(key, Key::Name(_)) {
            entries.push((key, value));
        }
    }
    for (key, value) in map {
        if matches!(key, Key::Id(_)) {
            entries.push((key, value));
        }
    }
    entries
}

impl Tree {
    /// 資源 `id` の内容を `leaf` にする (無ければ足す)。
    pub fn set(&mut self, id: ResourceId, leaf: Leaf) {
        self.kinds.entry(id.kind).or_default().entry(id.name).or_default().insert(id.language, leaf);
    }

    /// 資源 `id` を消す。在れば真。内容の無くなった名前と種類も消す。
    pub fn delete(&mut self, id: &ResourceId) -> bool {
        let Some(names) = self.kinds.get_mut(&id.kind) else { return false };
        let Some(languages) = names.get_mut(&id.name) else { return false };
        if languages.remove(&id.language).is_none() {
            return false;
        }
        if languages.is_empty() {
            names.remove(&id.name);
        }
        if names.is_empty() {
            self.kinds.remove(&id.kind);
        }
        true
    }

    /// 全ての資源と内容 (種類、名前、言語の順)。
    #[must_use]
    pub fn all(&self) -> Vec<(ResourceId, &Leaf)> {
        let mut all = Vec::new();
        for (kind, names) in &self.kinds {
            for (name, languages) in names {
                for (language, leaf) in languages {
                    all.push((ResourceId { kind: kind.clone(), name: name.clone(), language: *language }, leaf));
                }
            }
        }
        all
    }

    /// 節の形にする。`rva` は節のイメージの中の位置。4 GiB を超える、項目や文字列が 16 ビットに収まらない
    /// 表は `None`。
    #[must_use]
    pub fn serialize(&self, rva: u32) -> Option<Vec<u8>> {
        let kinds = ordered(&self.kinds);
        let mut names = Vec::new();
        for (_, each) in &kinds {
            names.push(ordered(each));
        }
        let layout = Layout::of(&kinds, &names)?;
        let mut out = Vec::new();
        directory(&mut out, &kinds, |index| Some(Item { string: *layout.kind_strings.get(index)?, target: layout.kind_directories.get(index)? | HIGH }))?;
        for (index, entries) in names.iter().enumerate() {
            let first = *layout.first_name.get(index)?;
            directory(&mut out, entries, |inner| {
                let at = first.checked_add(inner)?;
                Some(Item { string: *layout.name_strings.get(at)?, target: layout.name_directories.get(at)? | HIGH })
            })?;
        }
        let mut leaf = 0usize;
        for entries in &names {
            for (_, languages) in entries {
                header(&mut out, 0, u16::try_from(languages.len()).ok()?);
                for language in languages.keys() {
                    word(&mut out, u32::from(*language));
                    word(&mut out, layout.leaf(leaf)?);
                    leaf = leaf.checked_add(1)?;
                }
            }
        }
        let mut data_at = layout.data;
        for entries in &names {
            for (_, languages) in entries {
                for each in languages.values() {
                    let size = u32::try_from(each.data.len()).ok()?;
                    word(&mut out, rva.checked_add(data_at)?);
                    word(&mut out, size);
                    word(&mut out, each.codepage);
                    word(&mut out, 0);
                    data_at = data_at.checked_add(size.checked_next_multiple_of(4)?)?;
                }
            }
        }
        for ((kind, _), entries) in kinds.iter().zip(&names) {
            string(&mut out, kind)?;
            for (name, _) in entries {
                string(&mut out, name)?;
            }
        }
        out.resize(host(layout.data)?, 0);
        for entries in &names {
            for (_, languages) in entries {
                for each in languages.values() {
                    out.extend_from_slice(&each.data);
                    pad(&mut out, each.data.len().checked_next_multiple_of(4)?.checked_sub(each.data.len())?);
                }
            }
        }
        Some(out)
    }
}

/// `count` バイトを [`PADDING`] の先頭から繰り返して足す。
pub(super) fn pad(out: &mut Vec<u8>, count: usize) {
    for byte in PADDING.iter().cycle().take(count) {
        out.push(*byte);
    }
}

/// 位置の上位ビット (名前が文字列、指し先がディレクトリ)。
const HIGH: u32 = 0x8000_0000;
/// ディレクトリの頭のバイト数。
const HEADER: usize = 16;
/// ディレクトリの項目のバイト数。
const ENTRY: usize = 8;
/// 葉のバイト数。
const LEAF: usize = 16;

fn host(value: u32) -> Option<usize> {
    usize::try_from(value).ok()
}

/// ディレクトリの大きさ。
fn size_of_directory(entries: usize) -> Option<usize> {
    entries.checked_mul(ENTRY)?.checked_add(HEADER)
}

/// 各部の位置。
struct Layout {
    /// 種類ごとのディレクトリの位置。
    kind_directories: Vec<u32>,
    /// 種類ごとの、最初の名前の通し番号。
    first_name: Vec<usize>,
    /// (種類、名前) ごとのディレクトリの位置。
    name_directories: Vec<u32>,
    /// 最初の葉の位置。
    leaves: u32,
    /// 種類ごとの、文字列の種類の名前の位置 (番号の種類は `None`)。
    kind_strings: Vec<Option<u32>>,
    /// (種類、名前) ごとの、文字列の名前の位置 (番号の名前は `None`)。
    name_strings: Vec<Option<u32>>,
    /// 最初の内容の位置。
    data: u32,
}

impl Layout {
    fn of(kinds: &[(&Key, &Names)], names: &[Vec<(&Key, &Languages)>]) -> Option<Layout> {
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

    fn leaf(&self, index: usize) -> Option<u32> {
        self.leaves.checked_add(u32::try_from(index.checked_mul(LEAF)?).ok()?)
    }
}

fn word(out: &mut Vec<u8>, value: u32) {
    out.extend_from_slice(&value.to_le_bytes());
}

/// ディレクトリの頭 (Characteristics と TimeDateStamp は 0、版は 4.0)。
fn header(out: &mut Vec<u8>, named: u16, ids: u16) {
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
struct Item {
    /// 文字列の名前の位置。
    string: Option<u32>,
    /// 次の段のディレクトリか葉の位置と印。
    target: u32,
}

/// 名前か番号の項目のディレクトリ。`item` は項目の通し番号の指し先。
fn directory<V>(out: &mut Vec<u8>, entries: &[(&Key, V)], item: impl Fn(usize) -> Option<Item>) -> Option<()> {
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
fn string(out: &mut Vec<u8>, key: &Key) -> Option<()> {
    if let Key::Name(units) = key {
        out.extend_from_slice(&u16::try_from(units.len()).ok()?.to_le_bytes());
        for unit in units {
            out.extend_from_slice(&unit.to_le_bytes());
        }
    }
    Some(())
}
