//! sake の読んだ中身が、object と同じ。

use object::LittleEndian as LE;
use object::pe::{IMAGE_DIRECTORY_ENTRY_EXCEPTION, IMAGE_DIRECTORY_ENTRY_TLS, ImageRuntimeFunctionEntry, ImageTlsDirectory64};
use object::read::pe::{ImageNtHeaders, ImageOptionalHeader};
use proptest::prelude::*;
use sake::pe::{Defect, Feature, Image, PeError, Symbol, parse};
use sake_win64::unwind::Function;
use crate::theirs::differences;
use crate::tools::*;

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
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 20_000, ..ProptestConfig::default() })]

    /// x64 でも同じ。
    #[test]
    fn a_damaged_x64_header_still_reads_the_same_as_object(
        which in any::<prop::sample::Index>(),
        damage in proptest::collection::vec((any::<prop::sample::Index>(), any::<u8>()), 1..8),
    ) {
        damaged_same::<u64>(&EXES64, &DLLS64, which, damage)?;
    }
}
