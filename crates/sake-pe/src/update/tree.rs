//! 書き直す資源の表と、その `.rsrc` の節の形への組み立て (`UpdateResource`)。
//!
//! 組み立てる順は、根のディレクトリ、全ての種類のディレクトリ、全ての名前のディレクトリ、葉
//! (`IMAGE_RESOURCE_DATA_ENTRY`)、名前の文字列 (種類ごとに、種類の名前、その下の名前)、内容。内容は 4 バイトに揃え、
//! 揃える詰め物と節の残りは [`PADDING`] の先頭から繰り返す。規則は guest/upres.golden。

use sake_ordered::BTreeMap;
use sake_save::Save;

use crate::resources::Key;
mod layout;
use layout::{HIGH, Layout, word, header, Item, directory, string};

/// 内容の後ろと節の残りを埋める文字の並び。
pub const PADDING: &[u8; 16] = b"PADDINGXXPADDING";

/// 書き直した葉のコードページ (元の葉のコードページに依らず、Windows は 1252 を書く)。
const CODE_PAGE: u32 = 1252;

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
type Languages = BTreeMap<u16, Vec<u8>>;
/// 名前ごとの言語。
type Names = BTreeMap<Key, Languages>;

/// 種類、名前、言語の三段の資源の表。空の段は持たない。
#[derive(Clone, Debug, Default, PartialEq, Eq, Save)]
pub struct Tree {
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
    /// 資源 `id` の内容を `data` にする (無ければ足す)。
    pub fn set(&mut self, id: ResourceId, data: Vec<u8>) {
        self.kinds.entry(id.kind).or_default().entry(id.name).or_default().insert(id.language, data);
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
    pub fn all(&self) -> Vec<(ResourceId, &[u8])> {
        let mut all = Vec::new();
        for (kind, names) in &self.kinds {
            for (name, languages) in names {
                for (language, data) in languages {
                    all.push((ResourceId { kind: kind.clone(), name: name.clone(), language: *language }, data.as_slice()));
                }
            }
        }
        all
    }

    /// 節の形にする。`rva` は節のイメージの中の位置。4 GiB を超える、項目や文字列が 16 ビットに収まらない
    /// 表は `None`。
    #[must_use]
    pub(crate) fn serialize(&self, rva: u32) -> Option<Vec<u8>> {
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
                    let size = u32::try_from(each.len()).ok()?;
                    word(&mut out, rva.checked_add(data_at)?);
                    word(&mut out, size);
                    word(&mut out, CODE_PAGE);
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
                    out.extend_from_slice(each);
                    pad(&mut out, each.len().checked_next_multiple_of(4)?.checked_sub(each.len())?);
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

fn host(value: u32) -> Option<usize> {
    usize::try_from(value).ok()
}

