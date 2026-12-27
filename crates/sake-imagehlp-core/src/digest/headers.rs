//! 見出しと節の表の読み方と、番地 (RVA) からファイルの位置への対応。

use sake_num::{Absent, OrAbsent as _};
use sake_pe::u32_at;

use crate::checksum::NEW_HEADER;

/// 資源のディレクトリの番号。
pub(super) const RESOURCE: u32 = 2;
/// 取り込みのディレクトリの番号。
pub(super) const IMPORT: u32 = 1;
/// 証明書のディレクトリの番号。
pub(super) const SECURITY: u32 = 4;
/// 再配置のディレクトリの番号。
pub(super) const RELOCATION: u32 = 5;
/// 取り込み先の番地の表 (IAT) のディレクトリの番号。
pub(super) const ADDRESS_TABLE: u32 = 12;

/// 節の見出しのバイト数。
pub(super) const SECTION: usize = 40;

/// 写像の頁のバイト数。ファイルの終わりを含む頁の残りは 0 と読める。
const PAGE: u64 = 0x1000;

/// ファイル `file` の位置 `from` の 16 ビットの値。
fn half(file: &[u8], from: usize) -> Option<u16> {
    let pair = file.get(from..from.checked_add(2)?)?;
    Some(u16::from_le_bytes(pair.try_into().ok()?))
}

/// ファイル `file` の位置 `place` のバイト。ファイルの外は 0。
pub(super) fn at(file: &[u8], place: u64) -> u8 {
    usize::try_from(place).ok().and_then(|place| file.get(place).copied()).absent(Absent::PastEnd, 0)
}

/// データディレクトリの項目。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Directory {
    pub(super) rva: u32,
    pub(super) size: u32,
}

/// 節の見出し。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Section {
    name: [u8; 8],
    virtual_size: u32,
    pub(super) virtual_address: u32,
    pub(super) raw_size: u32,
    pub(super) raw: u32,
}

impl Section {
    /// 名前が `.debug` の節か。
    pub(super) fn is_debug(&self) -> bool {
        self.name.starts_with(b".debug\0")
    }

    /// ディレクトリ `directory` の全体が、節の仮想の範囲に収まるか。空のディレクトリは収まらない。
    pub(super) fn holds(&self, directory: Directory) -> bool {
        let end = directory.rva.wrapping_add(directory.size);
        directory.size != 0 && directory.rva >= self.virtual_address && u64::from(end) <= u64::from(self.virtual_address).saturating_add(u64::from(self.virtual_size))
    }
}

/// 像の見出し。
#[derive(Debug, Clone)]
pub(super) struct Headers<'a> {
    pub(super) file: &'a [u8],
    /// `PE` の見出しの位置。
    pub(super) lfanew: u32,
    /// 見出し (`PE` の印、ファイルの見出し、オプションの見出し) の長さ。
    pub(super) nt_length: usize,
    /// PE32+ か。
    pub(super) wide: bool,
    /// データディレクトリの並びの始まる位置。
    fixed: usize,
    /// 節の表の位置。
    pub(super) table: usize,
    pub(super) sections: Vec<Section>,
}

/// ファイルの見出しの先頭からの、オプションの見出しの位置。
pub(super) const OPTIONAL: usize = 24;

impl<'a> Headers<'a> {
    /// ファイル `file` の像。imagehlp が受けなければ `None`。
    pub(super) fn open(file: &'a [u8]) -> Option<Self> {
        if !file.starts_with(b"MZ") {
            return None;
        }
        let lfanew = u32_at(file, NEW_HEADER)?;
        let header = usize::try_from(lfanew).ok()?;
        if u32_at(file, header)? != 0x4550 {
            return None;
        }
        let optional = header.checked_add(OPTIONAL)?;
        let (wide, nt_length) = match half(file, optional)? {
            0x10B => (false, 248),
            0x20B => (true, 264),
            _ => return None,
        };
        let major = *file.get(optional.checked_add(2)?)?;
        let minor = *file.get(optional.checked_add(3)?)?;
        if major < 3 && minor < 5 {
            return None;
        }
        let count = usize::from(half(file, header.checked_add(6)?)?);
        if count == 0 || header.checked_add(nt_length)? > file.len() {
            return None;
        }
        let fixed = optional.checked_add(if wide { 112 } else { 96 })?;
        let table = optional.checked_add(usize::from(half(file, header.checked_add(20)?)?))?;
        let listed = file.get(table..table.checked_add(count.checked_mul(SECTION)?)?)?;
        let mut sections = Vec::with_capacity(count);
        for entry in listed.as_chunks::<SECTION>().0 {
            let mut name = [0; 8];
            name.copy_from_slice(entry.get(..8)?);
            sections.push(Section { name, virtual_size: u32_at(entry, 8)?, virtual_address: u32_at(entry, 12)?, raw_size: u32_at(entry, 16)?, raw: u32_at(entry, 20)? });
        }
        Some(Self { file, lfanew, nt_length, wide, fixed, table, sections })
    }

    /// 節の表が、データディレクトリより前の欄に重なるか。
    pub(super) const fn overlapped(&self) -> bool {
        self.table < self.fixed
    }

    /// ファイルの位置 `place` の 32 ビットの値 (頁の残りは 0)。
    pub(super) fn word(&self, place: u64) -> u32 {
        u32::from_le_bytes(core::array::from_fn(|i| at(self.file, place.saturating_add(u64::try_from(i).ok().absent(Absent::OutOfRange, 0)))))
    }

    /// オプションの見出しの位置 `field` の 32 ビットの値。
    fn optional(&self, field: usize) -> u32 {
        let place = u64::from(self.lfanew).saturating_add(u64::try_from(OPTIONAL.saturating_add(field)).ok().absent(Absent::OutOfRange, 0));
        self.word(place)
    }

    /// データディレクトリの並びの、オプションの見出しの中の位置。
    pub(super) const fn directories(&self) -> usize {
        if self.wide { 112 } else { 96 }
    }

    /// 番号 `index` のディレクトリ。NumberOfRvaAndSizes は見ない。
    pub(super) fn directory(&self, index: u32) -> Directory {
        let field = usize::try_from(index).ok().absent(Absent::OutOfRange, 0).saturating_mul(8).saturating_add(self.directories());
        Directory { rva: self.optional(field), size: self.optional(field.saturating_add(4)) }
    }

    /// NumberOfRvaAndSizes。
    pub(super) fn count(&self) -> u32 {
        self.optional(if self.wide { 108 } else { 92 })
    }

    /// 写像して読める終わり (ファイルの長さを頁に上げた値)。
    pub(super) fn bound(&self) -> u64 {
        u64::try_from(self.file.len()).ok().absent(Absent::OutOfRange, u64::MAX).div_ceil(PAGE).saturating_mul(PAGE)
    }

    /// 番地 `rva` を中身に持つ初めの節。
    pub(super) fn section_of(&self, rva: u32) -> Option<Section> {
        self.sections.iter().find(|s| rva >= s.virtual_address && u64::from(rva) < u64::from(s.virtual_address).saturating_add(u64::from(s.raw_size))).copied()
    }

    /// 番地 `rva` のファイルの位置 (ImageRvaToVa)。
    pub(super) fn mapped(&self, rva: u32) -> Option<u32> {
        let section = self.section_of(rva)?;
        section.raw.checked_add(rva.checked_sub(section.virtual_address)?)
    }

    /// ディレクトリの番地 `rva` のファイルの位置 (ImageDirectoryEntryToData)。見出しの中の番地はそのまま位置。
    pub(super) fn entry(&self, rva: u32) -> Option<u32> {
        if rva < self.optional(60) { Some(rva) } else { self.mapped(rva) }
    }
}
