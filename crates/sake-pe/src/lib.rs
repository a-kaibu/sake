//! PE の解析: ファイルのバイト列から、配置前のイメージを作る。32 ビットの PE32 と 64 ビットの PE32+ を同じコードで
//! 読み、違いは番地の幅の型 ([`Width`]) が持つ。
//!
//! ここはバイト列だけを見る。アドレス空間への配置、再配置の適用、import の解決は
//! sake のローダ が行う。壊れたファイル ([`PeError::Malformed`]・[`PeError::Truncated`]) と、
//! 正しいがこのローダの対応範囲に無いファイル ([`PeError::Unsupported`]) を区別する。

mod problem;
pub use problem::{Part, Defect, Feature, PeError};
mod model;
pub use model::{Symbol, Import, Tls, StackSizes, SubsystemVersion, Image};
mod header;
use header::{u16_at, rva_u32, name_at, name_str_at, DIR_EXPORT, DIR_IMPORT, DIR_RESOURCE, DIR_EXCEPTION, DIR_RELOC, DYNAMIC_BASE, DIR_TLS, DIR_LOAD_CONFIG, DIR_COM, optional, section_prot};
pub use header::u32_at;
mod tables;
use tables::{tls, Relocations, relocations, imports};

// Flux の標準ライブラリの篩型 (理由は crates/sake/src/lib.rs)。
#[cfg(flux)]
extern crate flux_core;

use sake_save::Save;
use sake_num::Clamped;
use std::rc::Rc;

use kome::{Access, Prot};

use sake_mem::guest::{GRANULE, PAGE, align_up, host_len, len64};

mod exports;
mod resources;
mod datafile;
pub use datafile::datafile_resources;
mod mapped;
pub use mapped::{PageRights, Slot, add_at, has_shared_section, parse_mapped, rebased};
mod seh;
mod unwind;
pub mod update;
mod width;

pub use self::seh::Handlers;
pub use self::exports::{Export, Exports};
pub use self::resources::{Data, Key, Resources};
pub use self::unwind::Functions;
pub use self::width::{Marks, Place, Width};

/// 受け付けるイメージの大きさの上限。
pub const MAX_IMAGE: u32 = 0x1000_0000;
/// 受け付ける import の数の上限。
pub const MAX_IMPORTS: usize = 0x1_0000;
/// 受け付ける名前の長さの上限。
pub const MAX_NAME: usize = 256;

/// `pages` のうち、`rva` から `len` バイトにかかるページへ権限を付ける。
#[flux_rs::spec(fn(&mut [Option<Prot>], u32, u32, Prot) -> Option<()>)]
fn mark(pages: &mut [Option<Prot>], rva: u32, len: u32, prot: Prot) -> Option<()> {
    let first = host_len(rva / PAGE);
    let end = host_len(align_up(rva.checked_add(len)?, sake_mem::guest::To(PAGE))? / PAGE);
    for page in pages.get_mut(first..end)? {
        *page = Some(prot);
    }
    Some(())
}

/// 番地の幅が `A` の実行ファイル (DLL でない PE) を解析する。
///
/// # 契約
/// - 拒む: 読めない、壊れた、または扱わない形の PE (DLL を含む) なら、その理由
/// - 後: 置く前の実行ファイルのイメージ (内容、ページの権限、再配置、import、export、TLS) @test(every_guest_image_reads_the_same_as_object)
/// - 失敗: 何も変えない @test(a_damaged_header_still_reads_the_same_as_object)
pub fn parse<A: Width>(file: &[u8]) -> Result<Image<A>, PeError> {
    parse_image(file, false)
}

/// 置いた x64 のイメージの頭 `header` (基底から読んだバイト) が指す関数の表。
///
/// # 契約
/// - 拒む: PE32+ の頭でない、`header` が任意ヘッダの終わりに届かない、または表がイメージの外なら `None`
/// - 後: 例外のディレクトリの表。ディレクトリが無ければ空の表 @test(sake-pe::unwind_search the_header_of_an_image_names_its_table)
#[must_use]
pub fn exception_table(header: &[u8]) -> Option<unwind::Functions> {
    if header.get(..2)? != b"MZ" {
        return None;
    }
    let pe = host_len(u32_at(header, 0x3C)?);
    if header.get(pe..pe.checked_add(4)?)? != b"PE\0\0" {
        return None;
    }
    let len = usize::from(u16_at(header, pe.checked_add(20)?)?);
    let optional = optional::<u64>(header, pe.checked_add(24)?, len).ok()?;
    let directory = optional.directories.get(DIR_EXCEPTION).copied().filter(|(rva, len)| *rva != 0 && *len != 0);
    unwind::functions(host_len(optional.size), directory).ok()
}

/// 番地の幅が `A` の DLL を解析する。
///
/// # 契約
/// - 拒む: 読めない、壊れた、または扱わない形の PE (DLL でないものを含む) なら、その理由
/// - 後: 置く前の DLL のイメージ @test(exports_are_read_by_name_ordinal_and_forward)
/// - 失敗: 何も変えない @test(any_damaged_library_keeps_the_runtime_whole)
pub fn parse_dll<A: Width>(file: &[u8]) -> Result<Image<A>, PeError> {
    parse_image(file, true)
}

/// PE のファイルを解析する。`dll` は DLL を求めるか。
fn parse_image<A: Width>(file: &[u8], dll: bool) -> Result<Image<A>, PeError> {
    if file.get(..2) != Some(b"MZ") {
        return Err(if file.len() < 2 { PeError::Truncated(Part::DosHeader) } else { PeError::Malformed(Defect::DosMagic) });
    }
    let pe = host_len(u32_at(file, 0x3C).ok_or(PeError::Truncated(Part::DosHeader))?);
    let coff = pe.checked_add(4).ok_or(PeError::Truncated(Part::CoffHeader))?;
    let short = PeError::Truncated(Part::CoffHeader);
    if file.get(pe..coff).ok_or(short)? != b"PE\0\0" {
        return Err(PeError::Malformed(Defect::PeMagic));
    }
    let coff_field = |offset: usize| coff.checked_add(offset).and_then(|at| u16_at(file, at)).ok_or(short);
    let machine = coff_field(0)?;
    let section_count = usize::from(coff_field(2)?);
    let optional_len = usize::from(coff_field(16)?);
    let characteristics = coff_field(18)?;
    if machine != A::MACHINE {
        return Err(PeError::Unsupported(Feature::Machine(machine)));
    }
    let optional_at = coff.checked_add(20).ok_or(short)?;
    let opt = optional::<A>(file, optional_at, optional_len)?;
    match (characteristics & 0x2000 != 0, dll) {
        (true, false) => return Err(PeError::Unsupported(Feature::Dll)),
        (false, true) => return Err(PeError::Unsupported(Feature::NotDll)),
        (true, true) | (false, false) => {}
    }

    let size = opt.image_size()?;
    let mut contents = vec![0u8; host_len(size)];
    let mut pages = vec![None; host_len(size / PAGE)];
    let headers = file.get(..host_len(opt.headers)).ok_or(PeError::Truncated(Part::Headers))?;
    contents.get_mut(..headers.len()).ok_or(PeError::Malformed(Defect::ImageSize))?.copy_from_slice(headers);
    mark(&mut pages, 0, opt.headers, Prot::READ).ok_or(PeError::Malformed(Defect::ImageSize))?;

    // セクションはヘッダの後ろに、アドレスの順に、重ならずに並ぶ。
    let table = optional_at.checked_add(optional_len).ok_or(PeError::Truncated(Part::SectionTable))?;
    let layout = PeError::Malformed(Defect::SectionLayout);
    let mut floor = align_up(opt.headers, sake_mem::guest::To(opt.section_align)).ok_or(layout)?;
    for index in 0..section_count {
        let short = PeError::Truncated(Part::SectionTable);
        let at = index.checked_mul(40).and_then(|offset| table.checked_add(offset)).ok_or(short)?;
        let field = |offset: usize| at.checked_add(offset).and_then(|at| u32_at(file, at)).ok_or(short);
        let (virtual_size, rva, raw_size, raw_at) = (field(8)?, field(12)?, field(16)?, field(20)?);
        let prot = section_prot(field(36)?);
        let span = if virtual_size == 0 { raw_size } else { virtual_size };
        let end = rva.checked_add(span).ok_or(layout)?;
        if span == 0 || !rva.is_multiple_of(opt.section_align) || rva < floor || end > size {
            return Err(layout);
        }
        floor = align_up(end, sake_mem::guest::To(opt.section_align)).ok_or(layout)?;
        mark(&mut pages, rva, span, prot).ok_or(layout)?;
        let needed = host_len(raw_size.min(span));
        if needed != 0 {
            let short = PeError::Truncated(Part::SectionData);
            let start = host_len(raw_at);
            if start.checked_add(needed).is_none_or(|end| end > file.len()) {
                return Err(short);
            }
            // Windows は節の揃えまでの生の中身も見せる (guest/imageview.golden の tail_nonzero)。
            let shown = align_up(span, sake_mem::guest::To(opt.section_align)).ok_or(layout)?.min(size.saturating_sub(rva));
            let source = file.get(start..).ok_or(short)?;
            let target = contents.get_mut(host_len(rva)..).ok_or(layout)?;
            for (to, from) in target.iter_mut().zip(source).take(host_len(raw_size.min(shown))) {
                *to = *from;
            }
        }
    }

    let entry = if opt.entry == 0 {
        None
    } else if opt.entry < size {
        Some(opt.entry)
    } else {
        return Err(PeError::Malformed(Defect::EntryPoint));
    };

    let directory = |index: usize| opt.directories.get(index).copied().filter(|(rva, len)| *rva != 0 && *len != 0);
    if directory(DIR_COM).is_some() {
        return Err(PeError::Unsupported(Feature::Managed));
    }
    let tls = directory(DIR_TLS).map(|(rva, len)| tls(&contents, opt.base, rva, len)).transpose()?;
    let Relocations { address: relocations, low: low_relocations } = match directory(DIR_RELOC) {
        Some((rva, len)) => relocations::<A>(&contents, rva, len)?,
        None => Relocations::default(),
    };
    let exports = match directory(DIR_EXPORT) {
        Some((rva, len)) => exports::exports(&contents, rva, len)?,
        None => Exports::default(),
    };
    let resources = directory(DIR_RESOURCE).map(|(rva, len)| resources::resources(&contents, rva, len)).transpose()?;
    let imports = match directory(DIR_IMPORT) {
        Some((rva, _)) => imports::<A>(&contents, rva)?,
        None => Vec::new(),
    };

    let marks = Marks { characteristics: opt.dll_characteristics, config: directory(DIR_LOAD_CONFIG), exceptions: directory(DIR_EXCEPTION) };
    let (handlers, functions) = A::exceptions(&contents, opt.base, &marks)?;
    Ok(Image {
        preferred_base: opt.base,
        entry,
        stack: opt.stack,
        subsystem: opt.subsystem,
        subsystem_version: opt.subsystem_version,
        relocatable: characteristics & 1 == 0,
        dynamic_base: opt.dll_characteristics & DYNAMIC_BASE != 0,
        handlers,
        functions,
        contents,
        pages,
        relocations,
        low_relocations,
        imports,
        tls,
        dll,
        exports,
        resources,
    })
}

