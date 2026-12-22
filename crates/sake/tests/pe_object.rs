//! PE の解析 (`sake::pe`) を、独立した解析器 (object) と突き合わせる。
//!
//! sake は扱わない形 (再配置の種類、求めた幅と違う PE、.NET など) を拒むので、「object が読む
//! ファイルを sake も読む」ではなく、sake が読み切ったファイルについて、読んだ中身が object の
//! 読み方と同じことを確かめる: 望む基底・入口・大きさ・サブシステム・スタック・DLL か、
//! セクションの中身と権限、import (モジュール・名前か序数・書く場所)、再配置 (番地の幅の場所と、x64 の HIGHLOW の場所)、
//! export (序数の基底・アドレス・転送・名前)、資源 (種類・名前・言語ごとの内容の位置と大きさ)。
//!
//! object は import・export の表と名前が一つのセクションの中にあるものだけを読む (Windows の
//! ローダはイメージのどこにあっても読む)。壊したヘッダで object がその表を読めないときは、その表は
//! 比べない。object はヘッダの形も sake より狭く読む (たとえば NumberOfRvaAndSizes が 0 のファイルを
//! 拒む。データディレクトリの無いイメージとして読むのは sake と Windows のローダ)。壊したヘッダで
//! object がファイルそのものを読めないときも比べない。試験のゲストでは、ファイルも全ての表も
//! object が読むことを求める (読めないものがあれば失敗にする)。
//!
//! 入力は Windows 実機で動かしている試験のゲスト (sake-testkit。PE32 と PE32+) と、そのヘッダを無作為に壊した
//! もの。配置した後の振る舞いは、ファイルの解析と別に Windows 実機の出力 (guest/*.golden) と比べる。

#[cfg(test)]
mod pe_object {
    use object::LittleEndian as LE;
    use object::pe::{IMAGE_DIRECTORY_ENTRY_BASERELOC, IMAGE_DIRECTORY_ENTRY_EXCEPTION, IMAGE_DIRECTORY_ENTRY_EXPORT, IMAGE_DIRECTORY_ENTRY_IMPORT, IMAGE_DIRECTORY_ENTRY_RESOURCE, IMAGE_DIRECTORY_ENTRY_TLS, IMAGE_FILE_DLL, IMAGE_REL_BASED_ABSOLUTE, IMAGE_REL_BASED_DIR64, IMAGE_REL_BASED_HIGHLOW, ImageNtHeaders32, ImageNtHeaders64, ImageRuntimeFunctionEntry, ImageTlsDirectory64};
    use object::read::pe::{ExportTarget, ImageNtHeaders, ImageOptionalHeader, ImageThunkData, PeFile, ResourceDirectory, ResourceDirectoryEntryData, ResourceNameOrId};
    use proptest::prelude::*;
    use sake::guest::PAGE;
    use sake::pe::{Defect, Export, Feature, Image, Key, PeError, Resources, Symbol, Width, parse, parse_dll};
    use sake_win64::unwind::Function;

    /// sake の番地の幅と、同じ形の object のヘッダ。
    trait Shape: Width {
        type Headers: ImageNtHeaders;
        /// 番地の幅の再配置の種類。
        const ADDRESS: u16;
    }

    impl Shape for u32 {
        type Headers = ImageNtHeaders32;
        const ADDRESS: u16 = IMAGE_REL_BASED_HIGHLOW;
    }

    impl Shape for u64 {
        type Headers = ImageNtHeaders64;
        const ADDRESS: u16 = IMAGE_REL_BASED_DIR64;
    }

    type Pe<'a, A> = PeFile<'a, <A as Shape>::Headers>;

    /// 試験のゲストの実行ファイルと DLL。
    const EXES: [(&str, &[u8]); 13] = [
        ("loadstr", sake_testkit::LOADSTR),
        ("dll", sake_testkit::DLL),
        ("headless", sake_testkit::HEADLESS),
        ("exit_during_read", sake_testkit::EXIT_DURING_READ),
        ("window", sake_testkit::WINDOW),
        ("gdi", sake_testkit::GDI),
        ("audio", sake_testkit::AUDIO),
        ("input", sake_testkit::INPUT),
        ("gui", sake_testkit::GUI),
        ("ddraw", sake_testkit::DDRAW),
        ("compute", sake_testkit::COMPUTE),
        ("tls", sake_testkit::TLS),
        ("critsec", sake_testkit::CRITSEC),
    ];
    const DLLS: [(&str, &[u8]); 2] = [("dllbase", sake_testkit::DLLBASE), ("dllmod", sake_testkit::DLLMOD)];
    /// x64 (PE32+) の実行ファイルと DLL。
    const EXES64: [(&str, &[u8]); 2] = [("shape", sake_testkit::x64::SHAPE), ("shape の低い形", sake_testkit::x64::SHAPE_LOW)];
    const DLLS64: [(&str, &[u8]); 1] = [("parts64", sake_testkit::x64::PARTS)];

    fn index(value: u32) -> usize {
        usize::try_from(value).unwrap()
    }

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
    fn differences<A: Shape>(file: &[u8], image: &Image<A>) -> (Vec<String>, Vec<&'static str>) {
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

    fn read<A: Width>(file: &[u8], dll: bool) -> Option<Image<A>> {
        if dll { parse_dll(file).ok() } else { parse(file).ok() }
    }

    /// `exes` と `dlls` を全て、sake が読み、object と同じに読む。読んだイメージ。
    fn all_same<A: Shape>(exes: &[(&str, &[u8])], dlls: &[(&str, &[u8])]) -> Vec<Image<A>> {
        let all = exes.iter().map(|(name, file)| (name, file, false)).chain(dlls.iter().map(|(name, file)| (name, file, true)));
        let images: Vec<Image<A>> = all.map(|(name, file, dll)| {
            // object は構造体の境に揃った列を読む (include_bytes! の列は揃っていない)。
            let file = file.to_vec();
            let file = file.as_slice();
            let image = read(file, dll).unwrap_or_else(|| panic!("{name}: sake が読めない"));
            let (found, unread) = differences(file, &image);
            assert!(found.is_empty(), "{name}:\n{}", found.join("\n"));
            assert!(unread.is_empty(), "{name}: object が読めない表 {unread:?}");
            assert!(dll || !image.imports.is_empty(), "{name}: import が無い (比べたことにならない)");
            image
        }).collect();
        assert!(images.iter().any(|image| image.dll && !image.exports.entries.is_empty()), "DLL に export が無い (比べたことにならない)");
        assert!(images.iter().any(|image| image.resources.is_some()), "資源を持つゲストが無い (比べたことにならない)");
        assert!(images.iter().any(|image| image.tls.is_some()), "TLS を持つゲストが無い");
        images
    }

    /// 試験のゲストは全て、sake が読み、object と同じに読む。
    #[test]
    fn every_guest_image_reads_the_same_as_object() {
        assert!(all_same::<u32>(&EXES, &DLLS).iter().all(|image| image.low_relocations.is_empty()));
        let images = all_same::<u64>(&EXES64, &DLLS64);
        assert!(images.iter().any(|image| !image.low_relocations.is_empty()), "x64 の HIGHLOW の再配置が無い (比べたことにならない)");
        assert!(images.iter().any(|image| image.imports.iter().any(|import| matches!(import.symbol, Symbol::Ordinal(_)))), "x64 の序数の import が無い");
        assert_eq!(images.iter().map(|image| image.preferred_base).collect::<Vec<_>>(), [0x1_4000_0000, 0x40_0000, 0x1_8000_0000]);
    }

    /// 番地の幅が違うファイルは、機械の番号を添えて拒む。
    #[test]
    fn a_file_of_the_other_width_is_refused_by_its_machine() {
        assert_eq!(parse::<u32>(sake_testkit::x64::SHAPE).err(), Some(PeError::Unsupported(Feature::Machine(0x8664))));
        assert_eq!(parse::<u64>(sake_testkit::TLS).err(), Some(PeError::Unsupported(Feature::Machine(0x14C))));
    }

    /// x64 の TLS のディレクトリの番地は、object が読んだ構造体と同じ。
    #[test]
    fn the_x64_thread_storage_reads_the_same_as_object() {
        for (name, file) in EXES64 {
            let file = file.to_vec();
            let image: Image<u64> = parse(&file).unwrap();
            let pe = Pe::<u64>::parse(file.as_slice()).unwrap();
            let theirs = pe.data_directories().get(IMAGE_DIRECTORY_ENTRY_TLS).unwrap().data(file.as_slice(), &pe.section_table()).unwrap();
            let (theirs, _) = object::pod::from_bytes::<ImageTlsDirectory64>(theirs).unwrap();
            let ours = image.tls.unwrap();
            assert_eq!(
                (ours.start, ours.end, ours.index, ours.callbacks, ours.zero_fill),
                (theirs.start_address_of_raw_data.get(LE), theirs.end_address_of_raw_data.get(LE), theirs.address_of_index.get(LE), theirs.address_of_call_backs.get(LE), theirs.size_of_zero_fill.get(LE)),
                "{name}",
            );
        }
    }

    /// x64 の関数の表の全ての項目は、object が読んだ構造体と同じで、その関数のどの番地からも引ける。関数の外の番地では、その項目を返さない。
    #[test]
    fn every_x64_function_is_found_by_each_of_its_addresses() {
        for (name, file, dll) in [(EXES64[0].0, EXES64[0].1, false), (EXES64[1].0, EXES64[1].1, false), (DLLS64[0].0, DLLS64[0].1, true)] {
            let file = file.to_vec();
            let image: Image<u64> = read(&file, dll).unwrap();
            let pe = Pe::<u64>::parse(file.as_slice()).unwrap();
            let bytes = pe.data_directories().get(IMAGE_DIRECTORY_ENTRY_EXCEPTION).unwrap().data(file.as_slice(), &pe.section_table()).unwrap();
            let theirs = object::pod::slice_from_all_bytes::<ImageRuntimeFunctionEntry>(bytes).unwrap();
            assert!(!theirs.is_empty(), "{name}: 関数が無い (比べたことにならない)");
            assert_eq!(index(image.functions.count()), theirs.len(), "{name}");
            for (at, entry) in theirs.iter().enumerate() {
                let function = Function { start: entry.begin_address.get(LE), end: entry.end_address.get(LE), unwind: entry.unwind_info_address_or_data.get(LE) };
                assert_eq!(image.functions.get(&image.contents, u32::try_from(at).unwrap()), Some(function), "{name}");
                for rva in function.start..function.end {
                    assert_eq!(image.functions.find(&image.contents, rva), Some(function), "{name} {rva:#x}");
                }
                for rva in [function.start.checked_sub(1).unwrap(), function.end] {
                    assert_ne!(image.functions.find(&image.contents, rva), Some(function), "{name} {rva:#x}");
                }
            }
            assert_eq!(image.functions.get(&image.contents, image.functions.count()), None);
            assert_eq!(image.functions.find(&image.contents, 0), None);
            assert_eq!(image.functions.find(&image.contents, u32::MAX), None);
        }
    }

    /// 関数の表がイメージの外に出る x64 のファイルは、壊れたファイルとして拒む。
    #[test]
    fn a_function_table_outside_the_image_is_refused() {
        let mut file = sake_testkit::x64::SHAPE.to_vec();
        let pe = index(u32::from_le_bytes(file[0x3C..0x40].try_into().unwrap()));
        let size = pe + 24 + 112 + 3 * 8 + 4;
        file[size..size + 4].copy_from_slice(&0x1000_0000u32.to_le_bytes());
        assert_eq!(parse::<u64>(&file).err(), Some(PeError::Malformed(Defect::Exceptions)));
    }

    /// NumberOfRvaAndSizes が 0 のファイル: sake はデータディレクトリの無いイメージとして読み、object は
    /// ファイルを拒む。壊したヘッダの試験はこの形を比べずに通す (無作為な試験が見つけた形)。
    #[test]
    fn no_data_directories_is_read_by_sake_and_refused_by_object() {
        let mut file = sake_testkit::DLL.to_vec();
        let pe = index(u32::from_le_bytes(file[0x3C..0x40].try_into().unwrap()));
        let count = pe + 24 + 92;
        assert_eq!(file[count], 0x10);
        file[count] = 0;
        let image: Image = parse(&file).unwrap();
        assert!(image.imports.is_empty() && image.relocations.is_empty() && image.exports.entries.is_empty() && image.tls.is_none());
        assert_eq!(differences(&file, &image), (Vec::new(), vec!["ファイル"]));
    }

    /// ヘッダとセクションの表の位置。壊す場所をこの中に絞る。
    fn header_len<A: Shape>(file: &[u8]) -> usize {
        Pe::<A>::parse(file).map_or(0x400, |pe| index(pe.nt_headers().optional_header().size_of_headers())).min(file.len())
    }

    /// `exes` と `dlls` の一つのヘッダを `damage` で壊して、sake が読み切ったなら object と同じに読む。
    fn damaged_same<A: Shape>(exes: &[(&str, &[u8])], dlls: &[(&str, &[u8])], which: prop::sample::Index, damage: Vec<(prop::sample::Index, u8)>) -> Result<(), TestCaseError> {
        let all: Vec<(&str, &[u8], bool)> = exes.iter().map(|(name, file)| (*name, *file, false)).chain(dlls.iter().map(|(name, file)| (*name, *file, true))).collect();
        let (name, original, dll) = *which.get(&all);
        let mut file = original.to_vec();
        let len = header_len::<A>(&file);
        let mut changed = Vec::new();
        for (at, byte) in damage {
            let at = at.index(len);
            changed.push(format!("{at:#x} {:#04x}→{byte:#04x}", file[at]));
            file[at] = byte;
        }
        if let Some(image) = read::<A>(&file, dll) {
            let (found, _) = differences(&file, &image);
            prop_assert!(found.is_empty(), "{name} ({}):\n{}", changed.join(", "), found.join("\n"));
        }
        Ok(())
    }

    proptest! {
        #![proptest_config(ProptestConfig { cases: 20_000, ..ProptestConfig::default() })]

        /// ヘッダを無作為に壊しても、sake が読み切ったなら object と同じに読む。
        #[test]
        fn a_damaged_header_still_reads_the_same_as_object(
            which in any::<prop::sample::Index>(),
            damage in proptest::collection::vec((any::<prop::sample::Index>(), any::<u8>()), 1..8),
        ) {
            damaged_same::<u32>(&EXES, &DLLS, which, damage)?;
        }

        /// x64 でも同じ。
        #[test]
        fn a_damaged_x64_header_still_reads_the_same_as_object(
            which in any::<prop::sample::Index>(),
            damage in proptest::collection::vec((any::<prop::sample::Index>(), any::<u8>()), 1..8),
        ) {
            damaged_same::<u64>(&EXES64, &DLLS64, which, damage)?;
        }
    }
}
