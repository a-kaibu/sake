//! object が読んだ中身。

use object::LittleEndian as LE;
use object::pe::{IMAGE_DIRECTORY_ENTRY_BASERELOC, IMAGE_DIRECTORY_ENTRY_EXPORT, IMAGE_DIRECTORY_ENTRY_IMPORT, IMAGE_DIRECTORY_ENTRY_RESOURCE, IMAGE_FILE_DLL, IMAGE_REL_BASED_ABSOLUTE, IMAGE_REL_BASED_HIGHLOW};
use object::read::pe::{ExportTarget, ImageNtHeaders, ImageOptionalHeader, ImageThunkData, ResourceDirectory, ResourceDirectoryEntryData, ResourceNameOrId};
use sake::guest::PAGE;
use sake::pe::{Export, Image, Key, Resources, Symbol};
use crate::tools::*;

/// 名前の文字 (UTF-8 でないバイトは置き換える。壊したヘッダのセクションの名前がそうなる)。
fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// object が読んだ import (モジュール・相手・書く場所)。
fn imports<A: Shape>(pe: &Pe<'_, A>) -> Result<Vec<(String, Symbol, u32)>, object::Error> {
    let mut found = Vec::new();
    let Some(table) = pe.import_table()? else { return Ok(found) };
    let mut descriptors = table.descriptors()?;
    while let Some(descriptor) = descriptors.next()? {
        let module = text(table.name(descriptor.name.get(LE))?);
        let first = descriptor.first_thunk.get(LE);
        let lookup = match descriptor.original_first_thunk.get(LE) {
            0 => first,
            lookup => lookup,
        };
        let mut thunks = table.thunks(lookup)?;
        let mut slot = first;
        while let Some(thunk) = thunks.next::<A::Headers>()? {
            let symbol = if thunk.is_ordinal() {
                Symbol::Ordinal(thunk.ordinal())
            } else {
                Symbol::Name(text(table.hint_name(thunk.address())?.1))
            };
            found.push((module.clone(), symbol, slot));
            slot = slot.checked_add(A::BYTES).unwrap();
        }
    }
    Ok(found)
}

/// object が読んだ再配置の場所 (詰め物を除く): 番地の幅の場所と、それより狭い HIGHLOW の場所。他の種類は sake が拒むので、ここに来ない。
fn relocations<A: Shape>(pe: &Pe<'_, A>, file: &[u8]) -> Result<(Vec<u32>, Vec<u32>), String> {
    let mut found = (Vec::new(), Vec::new());
    let blocks = pe.data_directories().relocation_blocks(file, &pe.section_table()).map_err(|error| error.to_string())?;
    let Some(mut blocks) = blocks else { return Ok(found) };
    while let Some(block) = blocks.next().map_err(|error| error.to_string())? {
        for relocation in block {
            match relocation.typ {
                IMAGE_REL_BASED_ABSOLUTE => {}
                kind if kind == A::ADDRESS => found.0.push(relocation.virtual_address),
                IMAGE_REL_BASED_HIGHLOW => found.1.push(relocation.virtual_address),
                other => return Err(format!("形に無い再配置の種類 {other}")),
            }
        }
    }
    Ok(found)
}

/// object が読んだ export: 序数の基底、アドレスの表 (転送は `"MODULE.Name"`・`"MODULE.#序数"`)、名前。
#[derive(Default)]
struct Theirs {
    base: u32,
    entries: Vec<Option<Export>>,
    names: Vec<(String, u32)>,
}

/// object で export を読む。
fn exports<A: Shape>(pe: &Pe<'_, A>) -> Result<Theirs, object::Error> {
    let Some(table) = pe.export_table()? else { return Ok(Theirs::default()) };
    let mut entries = Vec::new();
    for at in 0..table.addresses().len() {
        let address = table.address_by_index(u32::try_from(at).unwrap())?;
        entries.push(if address == 0 {
            None
        } else {
            Some(match table.target_from_address(address)? {
                ExportTarget::Address(rva) => Export::Code(rva),
                ExportTarget::ForwardByName(module, name) => Export::Forward(format!("{}.{}", text(module), text(name))),
                ExportTarget::ForwardByOrdinal(module, ordinal) => Export::Forward(format!("{}.#{ordinal}", text(module))),
            })
        });
    }
    let mut names = Vec::new();
    for (pointer, at) in table.name_iter() {
        names.push((text(table.name_from_pointer(pointer)?), u32::from(at)));
    }
    Ok(Theirs { base: table.ordinal_base(), entries, names })
}

/// sake が読んだ `image` が、object の読み方と食い違う所。
/// 二つ目は object が読めなかった表の名前。
pub fn differences<A: Shape>(file: &[u8], image: &Image<A>) -> (Vec<String>, Vec<&'static str>) {
    let mut found = Vec::new();
    let Ok(pe) = Pe::<A>::parse(file) else { return (Vec::new(), vec!["ファイル"]) };
    let mut same = |what: &str, ours: String, theirs: String| {
        if ours != theirs {
            found.push(format!("{what}: sake {ours}, object {theirs}"));
        }
    };
    let nt = pe.nt_headers();
    let optional = nt.optional_header();
    same("望む基底", image.preferred_base.wide().to_string(), optional.image_base().to_string());
    same("入口", format!("{:?}", image.entry), format!("{:?}", Some(optional.address_of_entry_point()).filter(|entry| *entry != 0)));
    same("スタックの予約", image.stack.reserve.wide().to_string(), optional.size_of_stack_reserve().to_string());
    same("スタックの確定", image.stack.commit.wide().to_string(), optional.size_of_stack_commit().to_string());
    same("サブシステム", image.subsystem.to_string(), optional.subsystem().to_string());
    same("DLL か", image.dll.to_string(), (nt.file_header().characteristics.get(LE) & IMAGE_FILE_DLL != 0).to_string());
    let size = optional.size_of_image().div_ceil(PAGE).checked_mul(PAGE).unwrap();
    same("イメージの大きさ", image.size().to_string(), size.to_string());
    for section in pe.section_table().iter() {
        let rva = section.virtual_address.get(LE);
        let (raw_at, raw_size) = section.pe_file_range();
        let span = match section.virtual_size.get(LE) {
            0 => section.size_of_raw_data.get(LE),
            virtual_size => virtual_size,
        };
        let copied = raw_size.min(span);
        let name = text(section.raw_name()).trim_end_matches('\0').to_owned();
        // ファイルから写すバイトが無いセクションでは、PointerToRawData は使わない。
        let raw_at = if copied == 0 { 0 } else { raw_at };
        let theirs = file.get(index(raw_at)..index(raw_at.saturating_add(copied)));
        let ours = image.contents.get(index(rva)..index(rva.saturating_add(copied)));
        let shown = |bytes: Option<&[u8]>| bytes.map_or_else(|| "範囲の外".to_owned(), |bytes| format!("{} バイト", bytes.len()));
        same(&format!("セクション {name} ({rva:#x}) の中身"), format!("{} {:?}", shown(ours), ours == theirs), format!("{} true", shown(theirs)));
        let characteristics = section.characteristics.get(LE);
        let wanted = kome::Prot::NONE.with_if(kome::Access::Read, characteristics & 0x4000_0000 != 0).with_if(kome::Access::Write, characteristics & 0x8000_0000 != 0).with_if(kome::Access::Execute, characteristics & 0x2000_0000 != 0);
        let first = index(rva / PAGE);
        let end = index(rva.checked_add(span).unwrap().div_ceil(PAGE));
        for (page, prot) in image.pages.iter().enumerate().take(end).skip(first) {
            same(&format!("セクション {name} のページ {page} の権限"), format!("{prot:?}"), format!("{:?}", Some(wanted)));
        }
    }
    // 大きさが 0 のデータディレクトリを sake は無いものとする (object は位置が 0 のときだけ)。
    // その違いの所は比べない。
    let mut unread = Vec::new();
    let present = |entry: usize| pe.data_directories().get(entry).is_some_and(|directory| directory.size.get(LE) != 0);
    if present(IMAGE_DIRECTORY_ENTRY_IMPORT) { match imports::<A>(&pe) {
        Ok(theirs) => {
            let ours: Vec<(String, Symbol, u32)> = image.imports.iter().map(|import| (import.module.as_ref().to_owned(), import.symbol.clone(), import.slot)).collect();
            same("import", format!("{ours:?}"), format!("{theirs:?}"));
        }
        Err(_) => unread.push("import"),
    } } else {
        same("import", format!("{:?}", image.imports), "[]".to_owned());
    }
    if present(IMAGE_DIRECTORY_ENTRY_BASERELOC) { match relocations::<A>(&pe, file) {
        Ok(theirs) => same("再配置", format!("{:?}", (&image.relocations, &image.low_relocations)), format!("{theirs:?}")),
        Err(_) => unread.push("再配置"),
    } } else {
        same("再配置", format!("{:?}", (&image.relocations, &image.low_relocations)), "([], [])".to_owned());
    }
    if present(IMAGE_DIRECTORY_ENTRY_EXPORT) { match exports::<A>(&pe) {
        Ok(theirs) => {
            if !theirs.entries.is_empty() {
                same("export の序数の基底", image.exports.base.to_string(), theirs.base.to_string());
            }
            same("export のアドレス", format!("{:?}", image.exports.entries), format!("{:?}", theirs.entries));
            same("export の名前", format!("{:?}", (0..).map_while(|at| image.exports.names.get(at)).collect::<Vec<_>>()), format!("{:?}", theirs.names));
        }
        Err(_) => unread.push("export"),
    } } else {
        same("export", format!("{:?}", image.exports.entries), "[]".to_owned());
    }
    if present(IMAGE_DIRECTORY_ENTRY_RESOURCE) { match resources::<A>(&pe, file) {
        Some(theirs) => {
            let ours: Vec<Resource> = image.resources.iter().flat_map(Resources::all).map(|((kind, name), data)| (key(kind), key(name), data.iter().map(|data| (data.language, data.rva, data.size, data.entry)).collect())).collect();
            same("資源", format!("{ours:?}"), format!("{theirs:?}"));
        }
        None => unread.push("資源"),
    } } else {
        same("資源", format!("{:?}", image.resources.is_some()), "false".to_owned());
    }
    (found, unread)
}

/// 資源の一つ: 種類、名前、言語ごとの (言語、RVA、大きさ、葉の RVA)。
type Resource = (String, String, Vec<(u16, u32, u32, u32)>);

fn key(key: &Key) -> String {
    match key {
        Key::Id(id) => format!("#{id}"),
        // 名前は単位の並びのまま比べる (対になっていないサロゲートを U+FFFD に潰すと別の名前が同じに見える)。
        Key::Name(units) => format!("{:?}", sake::text::Wtf8::from_units(units)),
    }
}

fn object_key(entry: object::pe::ImageResourceDirectoryEntry, directory: ResourceDirectory<'_>) -> Option<String> {
    match entry.name_or_id() {
        ResourceNameOrId::Id(id) => Some(format!("#{id}")),
        ResourceNameOrId::Name(name) => name.data(directory).ok().map(|units| format!("{:?}", sake::text::Wtf8::from_units(&units.iter().map(|unit| unit.get(LE)).collect::<Vec<u16>>()))),
    }
}

/// object が読む資源の三段 (種類、名前の順)。三段の形でなければ `None`。
fn resources<A: Shape>(pe: &Pe<'_, A>, file: &[u8]) -> Option<Vec<Resource>> {
    let directory = pe.data_directories().resource_directory(file, &pe.section_table()).ok()??;
    let base = pe.data_directories().get(IMAGE_DIRECTORY_ENTRY_RESOURCE)?.virtual_address.get(LE);
    let mut out = Vec::new();
    for kind in directory.root().ok()?.entries {
        let ResourceDirectoryEntryData::Table(names) = kind.data(directory).ok()? else { return None };
        for name in names.entries {
            let ResourceDirectoryEntryData::Table(languages) = name.data(directory).ok()? else { return None };
            let mut found = Vec::new();
            for language in languages.entries {
                let ResourceNameOrId::Id(id) = language.name_or_id() else { return None };
                let ResourceDirectoryEntryData::Data(data) = language.data(directory).ok()? else { return None };
                let entry = base.checked_add(language.offset_to_data_or_directory.get(LE))?;
                found.push((id, data.offset_to_data.get(LE), data.size.get(LE), entry));
            }
            out.push((object_key(*kind, directory)?, object_key(*name, directory)?, found));
        }
    }
    // sake は (種類、名前) の順に並べる (番号と文字列の順は鍵の型の順)。同じ順に並べて比べる。
    out.sort_by(|a, b| sort_key(&a.0).cmp(&sort_key(&b.0)).then(sort_key(&a.1).cmp(&sort_key(&b.1))));
    Some(out)
}

/// `key` の文字の並べ順 (番号が先、番号の値か文字列の UTF-16 の順)。
fn sort_key(key: &str) -> (u8, u32, Vec<u16>) {
    match key.strip_prefix('#').and_then(|id| id.parse::<u32>().ok()) {
        Some(id) => (0, id, Vec::new()),
        None => (1, 0, key.encode_utf16().collect()),
    }
}
