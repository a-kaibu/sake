//! 書き直しに使う見出しの欄。

use sake_mem::guest::host_len;
use sake_num::{Absent, OrAbsent as _};

use crate::{Defect, MAX_IMAGE, Part, PeError, u16_at, u32_at};

/// データディレクトリの番号。
pub(super) const RESOURCE: usize = 2;
pub(super) const RELOC: usize = 5;
pub(super) const DEBUG: usize = 6;

/// 節の見出し一つのバイト数。
const SECTION_SIZE: usize = 40;

/// 節の見出し。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Section {
    pub(super) name: [u8; 8],
    pub(super) virtual_size: u32,
    pub(super) address: u32,
    pub(super) raw_size: u32,
    pub(super) raw_at: u32,
    /// PointerToRelocations から Characteristics の前まで (行番号と再配置の欄)。
    pub(super) links: [u8; 12],
    pub(super) characteristics: u32,
}

impl Section {
    /// 足す資源の節。
    pub(super) const fn resource() -> Section {
        Section { name: *b".rsrc\0\0\0", virtual_size: 0, address: 0, raw_size: 0, raw_at: 0, links: [0; 12], characteristics: 0x4000_0040 }
    }

    /// イメージの中で占めるバイト数。
    pub(super) const fn span(&self) -> u32 {
        if self.virtual_size == 0 { self.raw_size } else { self.virtual_size }
    }

    /// 番地 `rva` を含むか。
    pub(super) fn holds(&self, rva: u32) -> bool {
        rva.checked_sub(self.address).is_some_and(|offset| offset < self.span().max(self.raw_size))
    }

    /// ファイルの位置 `at` を含むか。
    pub(super) fn keeps(&self, at: u32) -> bool {
        at.checked_sub(self.raw_at).is_some_and(|offset| self.raw_at != 0 && offset < self.raw_size)
    }
}

/// 見出しのうち、書き直しで読み書きする欄。
#[derive(Clone, Debug)]
pub(super) struct Headers {
    /// `PE\0\0` の位置。
    pe: usize,
    /// オプションヘッダの位置。
    optional: usize,
    /// データディレクトリの表の位置。
    directories_at: usize,
    /// 節の表の位置。
    table: usize,
    section_align: u32,
    file_align: u32,
    pub(super) size_of_headers: u32,
    pub(super) size_of_image: u32,
    pub(super) initialized_data: u32,
    directories: Vec<(u32, u32)>,
    pub(super) sections: Vec<Section>,
}

impl Headers {
    pub(super) fn parse(file: &[u8]) -> Result<Headers, PeError> {
        let dos = PeError::Truncated(Part::DosHeader);
        if file.get(..2) != Some(b"MZ") {
            return Err(PeError::Malformed(Defect::DosMagic));
        }
        let pe = host_len(u32_at(file, 0x3C).ok_or(dos)?);
        let coff = pe.checked_add(4).ok_or(dos)?;
        if file.get(pe..coff) != Some(b"PE\0\0") {
            return Err(PeError::Malformed(Defect::PeMagic));
        }
        let short = PeError::Truncated(Part::CoffHeader);
        let half = |at: usize| u16_at(file, at).ok_or(short);
        let count = usize::from(half(coff.checked_add(2).ok_or(short)?)?);
        let optional_len = usize::from(half(coff.checked_add(16).ok_or(short)?)?);
        let optional = coff.checked_add(20).ok_or(short)?;
        let small = PeError::Malformed(Defect::OptionalHeaderSize);
        let field = |offset: usize| optional.checked_add(offset).and_then(|at| u32_at(file, at)).ok_or(small);
        let count_at = match half(optional)? {
            0x10b => 92,
            0x20b => 108,
            magic => return Err(PeError::Unsupported(crate::Feature::OptionalMagic(magic))),
        };
        let directory_count = host_len(field(count_at)?);
        if directory_count > 16 {
            return Err(small);
        }
        let first = count_at.checked_add(4).ok_or(small)?;
        let directories_at = optional.checked_add(first).ok_or(small)?;
        let mut directories = Vec::new();
        for index in 0..directory_count {
            let at = index.checked_mul(8).and_then(|offset| offset.checked_add(first)).ok_or(small)?;
            directories.push((field(at)?, field(at.checked_add(4).ok_or(small)?)?));
        }
        let (section_align, file_align) = (field(32)?, field(36)?);
        if !section_align.is_power_of_two() || !file_align.is_power_of_two() {
            return Err(PeError::Malformed(Defect::Alignment));
        }
        let size_of_headers = field(60)?;
        if size_of_headers > MAX_IMAGE || host_len(size_of_headers) > file.len() {
            return Err(PeError::Truncated(Part::Headers));
        }
        let table = optional.checked_add(optional_len).ok_or(PeError::Truncated(Part::SectionTable))?;
        let cut = PeError::Truncated(Part::SectionTable);
        let mut sections = Vec::new();
        for index in 0..count {
            let at = index.checked_mul(SECTION_SIZE).and_then(|offset| offset.checked_add(table)).ok_or(cut)?;
            let word = |offset: usize| at.checked_add(offset).and_then(|at| u32_at(file, at)).ok_or(cut);
            let bytes = |offset: usize, len: usize| at.checked_add(offset).and_then(|start| file.get(start..start.checked_add(len)?)).ok_or(cut);
            sections.push(Section {
                name: bytes(0, 8)?.try_into().map_err(|_| cut)?,
                virtual_size: word(8)?,
                address: word(12)?,
                raw_size: word(16)?,
                raw_at: word(20)?,
                links: bytes(24, 12)?.try_into().map_err(|_| cut)?,
                characteristics: word(36)?,
            });
        }
        Ok(Headers {
            pe,
            optional,
            directories_at,
            table,
            section_align,
            file_align,
            size_of_headers,
            size_of_image: field(56)?,
            initialized_data: field(8)?,
            directories,
            sections,
        })
    }

    /// データディレクトリ `index` の (番地、大きさ)。無ければ (0, 0)。
    pub(super) fn directory(&self, index: usize) -> (u32, u32) {
        self.directories.get(index).copied().absent(Absent::NotFound, (0, 0))
    }

    /// データディレクトリ `index` を置く。表に無ければ `None`。
    pub(super) fn set_directory(&mut self, index: usize, entry: (u32, u32)) -> Option<()> {
        *self.directories.get_mut(index)? = entry;
        Some(())
    }

    /// 名前が `name` の節の番号。
    pub(super) fn position(&self, name: &[u8]) -> Option<usize> {
        let mut padded = [0u8; 8];
        padded.get_mut(..name.len())?.copy_from_slice(name);
        self.sections.iter().position(|section| section.name == padded)
    }

    pub(super) const fn file_aligned(&self, size: u32) -> Option<u32> {
        size.checked_next_multiple_of(self.file_align)
    }

    /// 節がイメージの中で揃えて占めるバイト数。
    pub(super) const fn aligned_span(&self, section: &Section) -> Option<u32> {
        section.span().checked_next_multiple_of(self.section_align)
    }

    /// 節の表の `index` 番目の前に足す節の (番地、ファイルの位置)。
    pub(super) fn vacancy(&self, index: usize) -> Option<(u32, u32)> {
        if let Some(next) = self.sections.get(index) {
            return Some((next.address, next.raw_at));
        }
        let mut address = self.size_of_headers.checked_next_multiple_of(self.section_align)?;
        let mut raw_at = self.size_of_headers;
        for section in &self.sections {
            address = address.max(section.address.checked_add(self.aligned_span(section)?)?);
            if section.raw_size != 0 {
                raw_at = raw_at.max(section.raw_at.checked_add(section.raw_size)?);
            }
        }
        Some((address, self.file_aligned(raw_at)?))
    }

    /// 節の表が収まる見出しの大きさ。最初の節の番地に届くなら `None`。
    pub(super) fn header_room(&self) -> Option<u32> {
        let end = self.sections.len().checked_mul(SECTION_SIZE)?.checked_add(self.table)?;
        let needed = self.file_aligned(u32::try_from(end).ok()?)?;
        let room = self.size_of_headers.max(needed);
        let first = self.sections.iter().map(|section| section.address).min();
        first.is_none_or(|first| room <= first).then_some(room)
    }

    /// 最後の節の番地に、そのファイルの大きさを節の揃えにしたものを足した SizeOfImage。
    pub(super) fn image_end(&self) -> Option<u32> {
        let last = self.sections.iter().max_by_key(|section| section.address)?;
        last.address.checked_add(last.raw_size.checked_next_multiple_of(self.section_align)?)
    }

    /// 番地 `rva` のファイルの位置。
    pub(super) fn file_position(&self, rva: u32) -> Option<u32> {
        let section = self.sections.iter().find(|section| section.holds(rva))?;
        let offset = rva.checked_sub(section.address)?;
        if offset < section.raw_size { section.raw_at.checked_add(offset) } else { None }
    }

    /// 節をイメージの番地に置いたもの。
    pub(super) fn map(&self, file: &[u8]) -> Result<Vec<u8>, PeError> {
        let bad = PeError::Malformed(Defect::SectionLayout);
        let mut size = self.size_of_headers;
        for section in &self.sections {
            size = size.max(section.address.checked_add(section.span().max(section.raw_size)).ok_or(bad)?);
        }
        if size > MAX_IMAGE {
            return Err(PeError::Malformed(Defect::ImageSize));
        }
        let mut image = vec![0u8; host_len(size)];
        for section in &self.sections {
            let start = host_len(section.raw_at).min(file.len());
            let stop = start.saturating_add(host_len(section.raw_size)).min(file.len());
            let source = file.get(start..stop).ok_or(bad)?;
            let to = host_len(section.address);
            image.get_mut(to..to.saturating_add(source.len())).ok_or(bad)?.copy_from_slice(source);
        }
        Ok(image)
    }

    /// 欄を `out` の見出しに書く。
    pub(super) fn write(&self, out: &mut [u8]) -> Option<()> {
        let count = u16::try_from(self.sections.len()).ok()?;
        put(out, self.pe.checked_add(6)?, &count.to_le_bytes())?;
        put(out, self.optional.checked_add(8)?, &self.initialized_data.to_le_bytes())?;
        put(out, self.optional.checked_add(56)?, &self.size_of_image.to_le_bytes())?;
        put(out, self.optional.checked_add(60)?, &self.size_of_headers.to_le_bytes())?;
        for (index, (rva, len)) in self.directories.iter().enumerate() {
            let at = index.checked_mul(8)?.checked_add(self.directories_at)?;
            put(out, at, &rva.to_le_bytes())?;
            put(out, at.checked_add(4)?, &len.to_le_bytes())?;
        }
        for (index, section) in self.sections.iter().enumerate() {
            let at = index.checked_mul(SECTION_SIZE)?.checked_add(self.table)?;
            put(out, at, &section.name)?;
            put(out, at.checked_add(8)?, &section.virtual_size.to_le_bytes())?;
            put(out, at.checked_add(12)?, &section.address.to_le_bytes())?;
            put(out, at.checked_add(16)?, &section.raw_size.to_le_bytes())?;
            put(out, at.checked_add(20)?, &section.raw_at.to_le_bytes())?;
            put(out, at.checked_add(24)?, &section.links)?;
            put(out, at.checked_add(36)?, &section.characteristics.to_le_bytes())?;
        }
        Some(())
    }
}

/// `out` の `at` に `bytes` を書く。
pub(super) fn put(out: &mut [u8], at: usize, bytes: &[u8]) -> Option<()> {
    out.get_mut(at..at.checked_add(bytes.len())?)?.copy_from_slice(bytes);
    Some(())
}
