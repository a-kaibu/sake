//! 資源のディレクトリ (.rsrc): `IMAGE_RESOURCE_DIRECTORY` の三段 (種類・名前・言語) と、葉の
//! `IMAGE_RESOURCE_DATA_ENTRY` (内容の RVA と大きさ)。
//!
//! 段の項目は、名前 (上位ビットが立てば `IMAGE_RESOURCE_DIR_STRING_U` への位置、そうでなければ 16 ビットの
//! 番号) と、指し先 (上位ビットが立てば次の段のディレクトリ、そうでなければ葉) の 8 バイト。位置は
//! ディレクトリの先頭からのバイト数。三段目の項目は葉、それより上は次の段のディレクトリでなければならない。

use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;
use sake_ordered::{BTreeMap};

use super::{Defect, PeError, u16_at, u32_at};
use sake_mem::guest::host_len;

/// 種類か名前: 16 ビットの番号か、ディレクトリに書かれたままの UTF-16 の文字列。
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Save)]
pub enum Key {
    /// 番号 (`MAKEINTRESOURCE`)。
    Id(u16),
    /// 文字列 (大文字と小文字を畳んでいない)。
    Name(Vec<u16>),
}

/// 一つの言語の資源の内容の在りか。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Data {
    /// 言語 (`LANGID`)。
    pub language: u16,
    /// 内容のイメージの中の位置。
    pub rva: u32,
    /// 内容のバイト数。
    pub size: u32,
    /// 葉 (`IMAGE_RESOURCE_DATA_ENTRY`) のイメージの中の位置 (FindResourceA の答えの HRSRC はこの番地)。
    pub entry: u32,
}

/// 資源の表: (種類、名前) ごとの、ディレクトリに並んだ順の言語。
#[derive(Clone, Debug, Default, PartialEq, Eq, Save)]
pub struct Resources {
    entries: BTreeMap<(Key, Key), Vec<Data>>,
}

impl Resources {
    /// 資源の表 `entries`。
    ///
    /// # 契約
    /// - 後: `entries` の通りの表 @test(sake::win16gui resources_are_found_by_name)
    #[must_use]
    pub const fn of(entries: BTreeMap<(Key, Key), Vec<Data>>) -> Resources {
        Resources { entries }
    }

    /// 種類 `kind`、名前 `name` の資源の言語ごとの在りか (ディレクトリの順)。
    ///
    /// # 契約
    /// - 拒む: その資源が無ければ空
    /// - 後: ディレクトリに並んだ順の言語ごとの在りか @test(every_guest_image_reads_the_same_as_object)
    #[must_use]
    pub fn languages(&self, kind: &Key, name: &Key) -> &[Data] {
        self.entries.get(&(kind.clone(), name.clone())).map(Vec::as_slice).absent(Absent::NotFound, &[])
    }

    /// 種類 `kind` の資源が一つでも在るか。
    ///
    /// # 契約
    /// - 後: (種類、何かの名前) の資源が在れば真 @test(sake::guests findres::the_default_host_matches_windows)
    #[must_use]
    pub fn has_kind(&self, kind: &Key) -> bool {
        self.entries.keys().any(|(each, _)| each == kind)
    }

    /// 番号 `kind` の種類のただ一つの資源。
    ///
    /// # 契約
    /// - 拒む: その種類の資源が無いか、名前か言語が二つ以上あれば `None`
    /// - 後: ただ一つの資源の在りか @test(sake::guests verother::the_default_host_matches_windows) @test(sake::guests krkrpaths::the_default_host_matches_windows)
    #[must_use]
    pub fn only(&self, kind: u16) -> Option<Data> {
        let mut found = None;
        for ((each, _), languages) in self.all() {
            if *each == Key::Id(kind) {
                for data in languages {
                    if found.is_some() {
                        return None;
                    }
                    found = Some(*data);
                }
            }
        }
        found
    }

    /// 資源の有る種類 (ディレクトリの順)。
    ///
    /// # 契約
    /// - 後: PE の決まりの順 (文字列の種類を単位の順、その後に番号の種類を番号の順) で重ならない種類 @test(sake::guests enumres::the_default_host_matches_windows)
    #[must_use]
    pub fn kinds(&self) -> Vec<&Key> {
        let mut kinds: Vec<&Key> = Vec::new();
        for (kind, _) in self.entries.keys() {
            if kinds.last() != Some(&kind) {
                kinds.push(kind);
            }
        }
        in_directory_order(kinds)
    }

    /// 種類 `kind` の名前 (ディレクトリの順)。
    ///
    /// # 契約
    /// - 後: [`Resources::kinds`] と同じ順の名前。種類が無ければ空 @test(sake::guests enumres::the_default_host_matches_windows)
    #[must_use]
    pub fn names(&self, kind: &Key) -> Vec<&Key> {
        let mut names = Vec::new();
        for (each, name) in self.entries.keys() {
            if each == kind {
                names.push(name);
            }
        }
        in_directory_order(names)
    }

    /// 内容と葉の位置を `to` で写した表。
    ///
    /// # 契約
    /// - 拒む: `to` が写せない位置があれば `None`
    /// - 後: 他は同じで、`rva` と `entry` が写した位置の表 @test(sake::guests datafile::the_default_host_matches_windows)
    #[must_use]
    pub(crate) fn moved(mut self, to: impl Fn(u32) -> Option<u32>) -> Option<Resources> {
        for languages in self.entries.values_mut() {
            for data in languages {
                data.rva = to(data.rva)?;
                data.entry = to(data.entry)?;
            }
        }
        Some(self)
    }

    /// 全ての資源 (種類、名前、言語ごとの在りか)。
    ///
    /// # 契約
    /// - 後: (種類、名前) の順の全ての資源 @test(every_guest_image_reads_the_same_as_object)
    pub fn all(&self) -> sake_ordered::Iter<'_, (Key, Key), Vec<Data>> {
        self.entries.iter()
    }
}

/// PE の資源のディレクトリの項目の順 (文字列の項目が先で、番号の項目が後。それぞれは小さい順)。
fn in_directory_order(mut keys: Vec<&Key>) -> Vec<&Key> {
    keys.sort_by_key(|key| (matches!(key, Key::Id(_)), *key));
    keys
}

/// ディレクトリの一つの項目。
struct Entry {
    key: Key,
    /// 指し先 (上位ビットを除いた、ディレクトリの先頭からの位置)。
    target: u32,
    /// 次の段のディレクトリを指すか。
    directory: bool,
}

/// 位置の上位ビット (名前が文字列、指し先がディレクトリ)。
const HIGH: u32 = 0x8000_0000;

/// 資源のディレクトリ (`rva` から `len` バイト) を読む。
///
/// # 契約
/// - 拒む: 欄や項目、名前の文字列がディレクトリの外、段の形が三段でない、葉がイメージの外を指すなら `Malformed(Resource)`
/// - 後: (種類、名前) ごとの言語の在りか @test(every_guest_image_reads_the_same_as_object)
/// - 失敗: 何も変えない @test(a_damaged_header_still_reads_the_same_as_object)
pub(crate) fn resources(contents: &[u8], rva: u32, len: u32) -> Result<Resources, PeError> {
    let bad = PeError::Malformed(Defect::Resource);
    let end = rva.checked_add(len).ok_or(bad)?;
    let dir = contents.get(host_len(rva)..host_len(end)).ok_or(bad)?;
    let mut entries = BTreeMap::new();
    for kind in level(dir, 0)? {
        if !kind.directory {
            return Err(bad);
        }
        for name in level(dir, kind.target)? {
            if !name.directory {
                return Err(bad);
            }
            let mut found = Vec::new();
            for language in level(dir, name.target)? {
                let Key::Id(id) = language.key else { return Err(bad) };
                if language.directory {
                    return Err(bad);
                }
                let at = host_len(language.target);
                let data_rva = u32_at(dir, at).ok_or(bad)?;
                let size = u32_at(dir, at.checked_add(4).ok_or(bad)?).ok_or(bad)?;
                let data_end = data_rva.checked_add(size).ok_or(bad)?;
                if host_len(data_end) > contents.len() {
                    return Err(bad);
                }
                let entry = rva.checked_add(language.target).ok_or(bad)?;
                found.push(Data { language: id, rva: data_rva, size, entry });
            }
            entries.insert((kind.key.clone(), name.key), found);
        }
    }
    Ok(Resources { entries })
}

/// ディレクトリの先頭から `at` の段の項目。
fn level(dir: &[u8], at: u32) -> Result<Vec<Entry>, PeError> {
    let bad = PeError::Malformed(Defect::Resource);
    let at = host_len(at);
    let named = usize::from(u16_at(dir, at.checked_add(12).ok_or(bad)?).ok_or(bad)?);
    let ids = usize::from(u16_at(dir, at.checked_add(14).ok_or(bad)?).ok_or(bad)?);
    let count = named.checked_add(ids).ok_or(bad)?;
    let mut entries = Vec::with_capacity(count);
    for index in 0..count {
        let item = index.checked_mul(8).and_then(|offset| offset.checked_add(at)).and_then(|offset| offset.checked_add(16)).ok_or(bad)?;
        let name = u32_at(dir, item).ok_or(bad)?;
        let target = u32_at(dir, item.checked_add(4).ok_or(bad)?).ok_or(bad)?;
        let key = if name & HIGH != 0 { Key::Name(string(dir, name & !HIGH)?) } else { Key::Id(u16::try_from(name).map_err(|_| bad)?) };
        entries.push(Entry { key, target: target & !HIGH, directory: target & HIGH != 0 });
    }
    Ok(entries)
}

/// ディレクトリの先頭から `at` の `IMAGE_RESOURCE_DIR_STRING_U` (16 ビットの長さと UTF-16)。
fn string(dir: &[u8], at: u32) -> Result<Vec<u16>, PeError> {
    let bad = PeError::Malformed(Defect::Resource);
    let at = host_len(at);
    let len = usize::from(u16_at(dir, at).ok_or(bad)?);
    let mut units = Vec::with_capacity(len);
    for index in 0..len {
        let offset = index.checked_mul(2).and_then(|offset| offset.checked_add(at)).and_then(|offset| offset.checked_add(2)).ok_or(bad)?;
        units.push(u16_at(dir, offset).ok_or(bad)?);
    }
    Ok(units)
}

#[cfg(test)]
mod tests;
