//! export の表 (`IMAGE_EXPORT_DIRECTORY`): DLL が他のイメージへ見せる関数とデータ。
//!
//! アドレスの表の項目は、イメージの中の位置 (RVA) か、表のディレクトリの範囲を指すなら別の
//! DLL の名前つきの項目への転送 (`"MODULE.Name"` または `"MODULE.#序数"`) である。名前の表は
//! 名前の順に並び、序数の表がアドレスの表の位置を引く。

use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;
use super::{Defect, MAX_IMPORTS, PeError, name_at, name_str_at, rva_u32};
use sake_mem::guest::host_len;

/// 一つの export。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Export {
    /// イメージの中の位置 (RVA)。
    #[save(1)]
    Code(#[save(1)] u32),
    /// 別の DLL の export への転送 (表に書かれたまま)。
    #[save(2)]
    Forward(#[save(1)] String),
}

/// export の表。
#[derive(Clone, Debug, Default, PartialEq, Eq, Save)]
pub struct Exports {
    /// 最初の項目の序数。
    #[save(1)]
    pub base: u32,
    /// アドレスの表 (序数 - base の位置)。空きの項目は `None`。
    #[save(2)]
    pub entries: Vec<Option<Export>>,
    /// 名前の表。
    #[save(3)]
    pub names: Names,
}

/// export の名前の表。名前ごとに文字列を確保せず、全ての名前を一つの文字列に続けて持つ。
#[derive(Clone, Debug, Default, PartialEq, Eq, Save)]
pub struct Names {
    /// 全ての名前を表の順に続けたもの。
    #[save(1)]
    text: String,
    /// 名前ごとの、`text` の中の終わりと、アドレスの表の位置。
    #[save(2)]
    rows: Vec<(usize, u32)>,
}

impl Names {
    /// 検証済みの名前とアドレスの表の位置の並びから作る。
    ///
    /// # 契約
    /// - 後: `found` の順の名前と位置。確保は `text` と `rows` の一つずつ @test(names_share_one_buffer_and_find_their_exports)
    ///
    /// 篩型で絞らない: 位置はどの値でも (覚えるだけ)
    fn new(found: &[(&str, u32)]) -> Names {
        let mut text = String::with_capacity(found.iter().fold(0, |sum: usize, (name, _)| sum.saturating_add(name.len())));
        let mut rows = Vec::with_capacity(found.len());
        for (name, position) in found {
            text.push_str(name);
            rows.push((text.len(), *position));
        }
        Names { text, rows }
    }

    /// 表の `at` 番目の名前とアドレスの表の位置。
    ///
    /// # 契約
    /// - 拒む: `at` が名前の数以上なら `None`
    /// - 後: `at` 番目 (表の順) の名前と位置 @test(names_share_one_buffer_and_find_their_exports)
    ///
    /// 篩型で絞らない: 番号はどの値でも (表の外なら None)
    #[must_use]
    pub fn get(&self, at: usize) -> Option<(&str, u32)> {
        let &(end, position) = self.rows.get(at)?;
        let start = at.checked_sub(1).and_then(|before| self.rows.get(before)).map(|&(end, _)| end).absent(Absent::Empty, 0);
        self.text.get(start..end).map(|name| (name, position))
    }

    /// 名前 `name` のアドレスの表の位置。
    ///
    /// # 契約
    /// - 拒む: その名前が無ければ `None`
    /// - 後: 名前 `name` (大文字小文字を区別する) の最初の位置 @test(exports_are_read_by_name_ordinal_and_forward)
    ///
    /// 篩型で絞らない: 位置はどの値でも (覚えた値を返すだけ)
    fn find(&self, name: &str) -> Option<u32> {
        let mut at = 0usize;
        while let Some((entry, position)) = self.get(at) {
            if entry == name {
                return Some(position);
            }
            at = at.checked_add(1)?;
        }
        None
    }
}

impl Exports {
    /// 名前で引く。
    ///
    /// # 契約
    /// - 拒む: その名前が無い、または指す項目が空なら `None`
    /// - 後: 名前 `name` (大文字小文字を区別する) の export @test(exports_are_read_by_name_ordinal_and_forward)
    #[must_use]
    pub fn by_name(&self, name: &str) -> Option<&Export> {
        let index = self.names.find(name)?;
        self.entries.get(host_len(index))?.as_ref()
    }

    /// 序数で引く。
    ///
    /// # 契約
    /// - 拒む: 序数が基底より小さい、表の外、または項目が空なら `None`
    /// - 後: 序数 `ordinal` の export @test(exports_are_read_by_name_ordinal_and_forward)
    #[must_use]
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    pub fn by_ordinal(&self, ordinal: u32) -> Option<&Export> {
        let index = ordinal.checked_sub(self.base)?;
        self.entries.get(host_len(index))?.as_ref()
    }
}

/// export のディレクトリ (`rva` から `len` バイト) を読む。
pub(super) fn exports(contents: &[u8], rva: u32, len: u32) -> Result<Exports, PeError> {
    let bad = PeError::Malformed(Defect::Export);
    let end = rva.checked_add(len).ok_or(bad)?;
    let field = |offset: u32| rva.checked_add(offset).and_then(|at| rva_u32(contents, at)).ok_or(bad);
    let (base, functions, named) = (field(16)?, field(20)?, field(24)?);
    let (addresses, names, ordinals) = (field(28)?, field(32)?, field(36)?);
    if host_len(functions) > MAX_IMPORTS || named > functions {
        return Err(bad);
    }
    let mut entries = Vec::with_capacity(host_len(functions));
    for index in 0..functions {
        let at = index.checked_mul(4).and_then(|offset| addresses.checked_add(offset)).ok_or(bad)?;
        let target = rva_u32(contents, at).ok_or(bad)?;
        entries.push(match target {
            0 => None,
            inside if (rva..end).contains(&inside) => Some(Export::Forward(forward(contents, inside)?)),
            code if host_len(code) < contents.len() => Some(Export::Code(code)),
            _ => return Err(bad),
        });
    }
    let mut listed = Vec::with_capacity(host_len(named));
    for index in 0..named {
        let name = index.checked_mul(4).and_then(|offset| names.checked_add(offset)).and_then(|at| rva_u32(contents, at)).ok_or(bad)?;
        let at = index.checked_mul(2).and_then(|offset| ordinals.checked_add(offset)).ok_or(bad)?;
        let pair = contents.get(host_len(at)..host_len(at).checked_add(2).ok_or(bad)?).ok_or(bad)?;
        let position = u32::from(u16::from_le_bytes(pair.try_into().map_err(|_| bad)?));
        if position >= functions {
            return Err(bad);
        }
        listed.push((name_str_at(contents, name)?, position));
    }
    Ok(Exports { base, entries, names: Names::new(&listed) })
}

/// 転送先の名前 (`MODULE.Name`)。点が一つ以上あり、両側が空でない。
fn forward(contents: &[u8], rva: u32) -> Result<String, PeError> {
    let text = name_at(contents, rva)?;
    match text.rsplit_once('.') {
        Some((module, symbol)) if !module.is_empty() && !symbol.is_empty() => Ok(text),
        Some(_) | None => Err(PeError::Malformed(Defect::Export)),
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;
    use crate::parse_dll;

    /// 組み込みの DLL の名前は、表の順にそのまま読めて、それぞれの名前で引ける。
    #[test]
    fn names_share_one_buffer_and_find_their_exports() {
        for bytes in [sake_crt::MSVCRT, sake_crt::KERNELBASE] {
            let exports = parse_dll::<u32>(bytes).unwrap().exports;
            let names: Vec<&str> = (0..).map_while(|at| exports.names.get(at)).map(|(name, _)| name).collect();
            assert!(!names.is_empty());
            assert!(names.is_sorted());
            assert_eq!(exports.names.text, names.concat());
            assert_eq!(exports.names.text.capacity(), exports.names.text.len());
            for name in names {
                assert!(exports.by_name(name).is_some(), "{name}");
            }
        }
    }

    proptest! {
        /// 序数は、base から順に数えた項目を指す。空きの項目と、表の外は無い。
        #[test]
        fn an_ordinal_counts_from_the_base(base in prop_oneof![any::<u32>(), 0..5u32, 0xFFFF_FFFA..=u32::MAX], codes in prop::collection::vec(prop::option::of(any::<u32>()), 0..6), asked in prop_oneof![any::<u32>(), 0..12u32]) {
            let entries: Vec<Option<Export>> = codes.iter().map(|code| code.map(Export::Code)).collect();
            let exports = Exports { base, entries: entries.clone(), names: Names::new(&[]) };
            let mut counted = (u64::from(base)..).zip(&entries);
            prop_assert_eq!(exports.by_ordinal(asked), counted.find(|(ordinal, _)| *ordinal == u64::from(asked)).and_then(|(_, entry)| entry.as_ref()));
        }
    }

    #[test]
    fn malformed_names_and_ordinals_are_refused() {
        let mut contents = [0; 256];
        for (slot, value) in [
            (0x20, 100u32), (0x24, 3), (0x28, 2), (0x2c, 0x38), (0x30, 0x48), (0x34, 0x50),
            (0x38, 0xa0), (0x3c, 0x64), (0x48, 0x84), (0x4c, 0x8a),
        ] {
            contents[slot..slot + 4].copy_from_slice(&value.to_le_bytes());
        }
        contents[0x52] = 1;
        contents[0x64..0x68].copy_from_slice(b"X.Y\0");
        contents[0x84..0x8a].copy_from_slice(b"_read\0");
        contents[0x8a..0x92].copy_from_slice(b"forward\0");
        let read = exports(&contents, 0x10, 0x70).unwrap();
        assert_eq!([read.names.get(0), read.names.get(1), read.names.get(2)], [Some(("_read", 0)), Some(("forward", 1)), None]);
        assert_eq!(read.by_name("_read"), Some(&Export::Code(0xa0)));
        assert_eq!(read.by_name("forward"), Some(&Export::Forward("X.Y".to_owned())));
        assert_eq!(read.by_name("FORWARD"), None);
        assert_eq!(read.by_name("missing"), None);
        assert_eq!(read.by_ordinal(100), read.by_name("_read"));
        assert_eq!(read.by_ordinal(101), read.by_name("forward"));
        assert_eq!(read.by_ordinal(102), None);
        let uncorrupted = contents;
        contents[0x86] = b' ';
        assert_eq!(exports(&contents, 0x10, 0x70), Err(PeError::Malformed(Defect::Name)));
        contents = uncorrupted;
        contents[0x50] = 3;
        assert_eq!(exports(&contents, 0x10, 0x70), Err(PeError::Malformed(Defect::Export)));
    }
}
