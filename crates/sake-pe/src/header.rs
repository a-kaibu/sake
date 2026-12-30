//! 表題の読み方: 大きさと、表の場所。

use super::*;

/// `at` の 16 ビット (リトルエンディアン)。
pub(super) fn u16_at(bytes: &[u8], at: usize) -> Option<u16> {
    let end = at.checked_add(2)?;
    Some(u16::from_le_bytes(bytes.get(at..end)?.try_into().ok()?))
}

/// 中身の `at` からの 32 ビット。
#[must_use]
pub fn u32_at(bytes: &[u8], at: usize) -> Option<u32> {
    let end = at.checked_add(4)?;
    Some(u32::from_le_bytes(bytes.get(at..end)?.try_into().ok()?))
}

/// イメージの中の位置 (RVA) から 32 ビットを読む。
pub(super) fn rva_u32(contents: &[u8], rva: u32) -> Option<u32> {
    u32_at(contents, host_len(rva))
}

/// イメージの中の、0 で終わる表示可能な ASCII の名前。
pub(super) fn name_at(contents: &[u8], rva: u32) -> Result<String, PeError> {
    name_str_at(contents, rva).map(str::to_owned)
}

/// 名前を所有せずに PE の中から読む。
pub(super) fn name_str_at(contents: &[u8], rva: u32) -> Result<&str, PeError> {
    let bad = PeError::Malformed(Defect::Name);
    let tail = contents.get(host_len(rva)..).ok_or(bad)?;
    let len = tail.iter().take(MAX_NAME.saturating_add(1)).position(|byte| *byte == 0).ok_or(bad)?;
    let text = tail.get(..len).ok_or(bad)?;
    if text.is_empty() || !text.iter().all(u8::is_ascii_graphic) {
        return Err(bad);
    }
    core::str::from_utf8(text).map_err(|_| bad)
}

/// オプションヘッダのうち、配置に使う項目。
pub(super) struct Optional<A> {
    pub(super) entry: u32,
    pub(super) base: A,
    pub(super) section_align: u32,
    pub(super) size: u32,
    pub(super) headers: u32,
    pub(super) subsystem: u16,
    pub(super) subsystem_version: SubsystemVersion,
    pub(super) dll_characteristics: u16,
    pub(super) stack: StackSizes<A>,
    pub(super) directories: Vec<(u32, u32)>,
}

impl<A: Width> Optional<A> {
    /// ページに揃えたイメージの大きさ。
    pub(super) fn image_size(&self) -> Result<u32, PeError> {
        if !self.section_align.is_power_of_two() {
            return Err(PeError::Malformed(Defect::Alignment));
        }
        if self.section_align < PAGE {
            return Err(PeError::Unsupported(Feature::LowAlignment));
        }
        let size = align_up(self.size, sake_mem::guest::To(PAGE)).ok_or(PeError::Malformed(Defect::ImageSize))?;
        if size == 0 || size > MAX_IMAGE || self.headers > size || self.headers == 0 {
            return Err(PeError::Malformed(Defect::ImageSize));
        }
        if !self.base.wide().is_multiple_of(u64::from(GRANULE)) || self.base.after(size).is_none() {
            return Err(PeError::Malformed(Defect::ImageBase));
        }
        Ok(size)
    }
}

/// データディレクトリの番号。
pub(super) const DIR_EXPORT: usize = 0;

pub(super) const DIR_IMPORT: usize = 1;

pub(super) const DIR_RESOURCE: usize = 2;

pub(super) const DIR_EXCEPTION: usize = 3;

pub(super) const DIR_RELOC: usize = 5;

/// IMAGE_DLLCHARACTERISTICS_DYNAMIC_BASE。
pub(super) const DYNAMIC_BASE: u16 = 0x40;

pub(super) const DIR_TLS: usize = 9;

pub(super) const DIR_LOAD_CONFIG: usize = 10;

pub(super) const DIR_COM: usize = 14;

/// データディレクトリの表 (`table` から `count` 個) の (番地、大きさ)。`field` はオプションヘッダの 32 ビットの欄。
pub(crate) fn directory_entries(count: usize, table: usize, field: impl Fn(usize) -> Result<u32, PeError>) -> Result<Vec<(u32, u32)>, PeError> {
    let small = PeError::Malformed(Defect::OptionalHeaderSize);
    let mut directories = Vec::new();
    for index in 0..count {
        let entry = index.checked_mul(8).and_then(|offset| offset.checked_add(table)).ok_or(small)?;
        directories.push((field(entry)?, field(entry.checked_add(4).ok_or(small)?)?));
    }
    Ok(directories)
}

/// 入口、基底、セクションの粒度、大きさ、ヘッダの大きさ、サブシステムとその版、DllCharacteristics、スタックの予約と確定、データディレクトリ。
pub(super) fn optional<A: Width>(bytes: &[u8], at: usize, len: usize) -> Result<Optional<A>, PeError> {
    let short = PeError::Truncated(Part::OptionalHeader);
    let header = bytes.get(at..at.checked_add(len).ok_or(short)?).ok_or(short)?;
    let magic = u16_at(header, 0).ok_or(PeError::Malformed(Defect::OptionalHeaderSize))?;
    if magic != A::MAGIC {
        return Err(PeError::Unsupported(Feature::OptionalMagic(magic)));
    }
    let small = PeError::Malformed(Defect::OptionalHeaderSize);
    let field = |offset: usize| u32_at(header, offset).ok_or(small);
    // スタックとヒープの大きさの 4 つの番地の幅の欄までは、二つの形で位置が同じ。
    let sized = |index: usize| host_len(A::BYTES).checked_mul(index).and_then(|offset| offset.checked_add(72)).ok_or(small);
    let address = |offset: usize| A::read(header, offset).ok_or(small);
    let loader = sized(4)?;
    let count = host_len(field(loader.checked_add(4).ok_or(small)?)?);
    let table = loader.checked_add(8).ok_or(small)?;
    if count > 16 {
        return Err(small);
    }
    let directories = directory_entries(count, table, field)?;
    Ok(Optional {
        entry: field(16)?,
        base: address(A::BASE)?,
        section_align: field(32)?,
        size: field(56)?,
        headers: field(60)?,
        subsystem: u16_at(header, 68).ok_or(small)?,
        subsystem_version: SubsystemVersion { major: u16_at(header, 48).ok_or(small)?, minor: u16_at(header, 50).ok_or(small)? },
        dll_characteristics: u16_at(header, 70).ok_or(small)?,
        stack: StackSizes { reserve: address(sized(0)?)?, commit: address(sized(1)?)? },
        directories,
    })
}

/// セクションの特性から権限を決める。
pub(super) const fn section_prot(characteristics: u32) -> Prot {
    Prot::NONE
        .with_if(Access::Read, characteristics & 0x4000_0000 != 0)
        .with_if(Access::Write, characteristics & 0x8000_0000 != 0)
        .with_if(Access::Execute, characteristics & 0x2000_0000 != 0)
}
