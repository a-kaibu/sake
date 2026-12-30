//! NE の解析の試験。ファイルの中身 (イメージ) を無作為に作り、仕様の表の並びで書き出したファイルを読み戻す。

use proptest::prelude::*;

use super::*;

mod strategies;
mod writer;

use strategies::image;
use writer::{number, sum, write};

/// 読めたイメージの番号と位置が、全てイメージとファイルの中を指すこと。
fn assert_whole(image: &Image, file: &[u8]) {
    let known = |far: Far| assert!(far.segment.index() < image.segments.len());
    image.start.into_iter().for_each(known);
    if let Stack::At(far) = image.stack {
        known(far);
    }
    if let AutoData::Single(auto) | AutoData::Multiple(auto) = image.auto_data {
        assert!(matches!(image.segments[auto.index()].kind, Kind::Data { .. }));
    }
    for ordinal in 1..=number(image.entries.count()) {
        match image.entries.get(ordinal).map(|entry| entry.place) {
            Some(Place::Fixed(far) | Place::Moveable(far)) => known(far),
            Some(Place::Constant(_)) | None => {}
        }
    }
    for segment in &image.segments {
        assert!((1..=0x1_0000).contains(&segment.contents.len()));
        for relocation in &segment.relocations {
            match &relocation.target {
                Target::Internal(far) => known(*far),
                Target::Entry(ordinal) => assert!(image.entries.get(*ordinal).is_some()),
                Target::Ordinal { module, .. } | Target::Named { module, .. } => assert!(*module < image.modules.len()),
                Target::Coprocessor(_) => {}
            }
            assert!(!relocation.sites.is_empty());
            for site in &relocation.sites {
                assert!(sum([usize::from(*site), relocation.source.width()]) <= segment.contents.len());
            }
        }
    }
    for resource in &image.resources {
        assert!(sum([resource.start, resource.len]) <= file.len());
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    /// 書き出したファイルは、元のイメージに読み戻る。
    #[test]
    fn a_written_file_reads_back(image in image(), resident in any::<prop::sample::Index>()) {
        let file = write(&image, resident.index(sum([image.names.rows().len(), 1])));
        let read = parse(&file).unwrap();
        assert_whole(&read, &file);
        prop_assert_eq!(read, image);
    }

    /// どこを壊し、どこで切ったファイルも、解析は止まらず、読めたものは外を指さない。
    #[test]
    fn damaged_files_never_point_outside(image in image(), spots in prop::collection::vec((any::<prop::sample::Index>(), any::<bool>(), any::<u8>()), 1..5), cut in prop::option::of(any::<prop::sample::Index>())) {
        let mut file = write(&image, 0);
        for (at, head, value) in spots {
            // 半分はヘッダと表 (0x200 まで) を壊す。
            let len = if head { 0x200 } else { file.len() };
            file[at.index(len)] = value;
        }
        if let Some(cut) = cut {
            file.truncate(cut.index(file.len()));
        }
        if let Ok(read) = parse(&file) {
            assert_whole(&read, &file);
        }
    }
}

/// 一つのデータのセグメントだけのイメージ。
fn small() -> Image {
    let segment = Segment { kind: Kind::Data { read_only: false }, moveable: false, preload: true, discardable: false, contents: vec![1; 16], relocations: Vec::new() };
    Image {
        library: false,
        segments: vec![segment],
        auto_data: AutoData::Multiple(SegmentNumber(1)),
        heap: 0x400,
        stack_size: 0x1400,
        start: None,
        stack: Stack::AfterData,
        expected: Version { major: 3, minor: 10 },
        module: Name::new(b"SMALL").unwrap(),
        names: Names::default(),
        entries: Entries::default(),
        modules: Vec::new(),
        resources: Vec::new(),
    }
}

/// `at` (NE のヘッダの頭から) を `value` に書き換えて読む。
fn patched(at: usize, value: u16) -> Result<Image, NeError> {
    let mut file = write(&small(), 0);
    file[sum([0x40, at])..][..2].copy_from_slice(&value.to_le_bytes());
    parse(&file)
}

#[test]
fn other_files_are_refused_by_their_magic() {
    let file = write(&small(), 0);
    assert_eq!(parse(&file), Ok(small()));
    assert_eq!(parse(b"M"), Err(NeError::Truncated(Part::DosHeader)));
    assert_eq!(parse(b"ZM"), Err(NeError::Malformed(Defect::DosMagic)));
    assert_eq!(parse(b"ZMxx"), Err(NeError::Malformed(Defect::DosMagic)));
    assert_eq!(parse(&file[..0x3F]), Err(NeError::Truncated(Part::DosHeader)));
    assert_eq!(parse(&file[..0x41]), Err(NeError::Truncated(Part::Header)));
    assert_eq!(parse(&file[..0x7F]), Err(NeError::Truncated(Part::Header)));
    assert_eq!(patched(0, 0x4550), Err(NeError::Malformed(Defect::NeMagic)));
    // 対象の OS と、読み込みの印。
    assert_eq!(patched(0x36, 1), Err(NeError::Unsupported(Feature::System(1))));
    assert_eq!(patched(0x0C, 0x0802), Err(NeError::Unsupported(Feature::SelfLoading)));
    assert_eq!(patched(0x0C, 0x2002), Err(NeError::Unsupported(Feature::LinkErrors)));
    assert_eq!(patched(0x1C, 0xFE), Err(NeError::Malformed(Defect::SegmentCount)));
    // 上限ちょうどの数は受け付けて、セグメントの表の後ろの中身を読む (ここでは別の表なので、行として壊れている)。
    assert_ne!(patched(0x1C, MAX_SEGMENTS), Err(NeError::Malformed(Defect::SegmentCount)));
    // セグメントの印と、内容より小さい割り当て。
    assert_eq!(patched(0x44, 0x0009), Err(NeError::Unsupported(Feature::Iterated)));
    assert_eq!(patched(0x46, 15), Err(NeError::Malformed(Defect::SegmentSize)));
}

#[test]
fn auto_data_is_a_data_segment() {
    let bad = Err(NeError::Malformed(Defect::AutoData));
    // 番号が無い、一つと実体ごとの両方の印、コードを指す。
    assert_eq!(patched(0x0E, 0), bad);
    assert_eq!(patched(0x0C, 3), bad);
    assert_eq!(patched(0x44, 0x0040), bad);
    assert_eq!(patched(0x0E, 2), Err(NeError::Malformed(Defect::SegmentNumber)));
    // 印の無いファイルと、番号の無い DLL は自動データを持たない。
    assert_eq!(patched(0x0C, 0).unwrap().auto_data, AutoData::None);
    let mut library = write(&small(), 0);
    library[0x40 + 0x0C..][..4].copy_from_slice(&[1, 0x80, 0, 0]);
    assert_eq!(parse(&library).unwrap().auto_data, AutoData::None);
}

#[test]
fn entries_are_numbered_across_bundles() {
    // 二つの動かない入口、三つの使わない序数、一つの動かせる入口、一つの定数。
    let table = [2, 1, 1, 0x10, 0, 2, 0x20, 0, 3, 0, 1, 0xFF, 3, 0xCD, 0x3F, 2, 0x30, 0, 1, 0xFE, 1, 0x34, 0x12, 0];
    let read = |bytes: &[u8], segments| entries::read(bytes, 0, number(bytes.len()), segments);
    let entries = read(&table, 2).unwrap();
    assert_eq!(entries.count(), 7);
    let at = |segment, offset| Far { segment: SegmentNumber(segment), offset };
    assert_eq!(entries.get(0), None);
    assert_eq!(entries.get(1), Some(Entry { place: Place::Fixed(at(1, 0x10)), exported: true, shared_data: false }));
    assert_eq!(entries.get(2), Some(Entry { place: Place::Fixed(at(1, 0x20)), exported: false, shared_data: true }));
    assert_eq!((3..=5).map(|ordinal| entries.get(ordinal)).collect::<Vec<_>>(), [None; 3]);
    assert_eq!(entries.get(6), Some(Entry { place: Place::Moveable(at(2, 0x30)), exported: true, shared_data: true }));
    assert_eq!(entries.get(7), Some(Entry { place: Place::Constant(0x1234), exported: true, shared_data: false }));
    assert_eq!(entries.get(8), None);
    assert_eq!(entries.iter().map(Some).collect::<Vec<_>>(), [1, 2, 6, 7].map(|ordinal| entries.get(ordinal)));
    assert_eq!(read(&table, 1), Err(NeError::Malformed(Defect::SegmentNumber)));
    for cut in 1..table.len() {
        assert_eq!(read(&table[..cut], 2), Err(NeError::Truncated(Part::EntryTable)), "{cut}");
    }
    assert_eq!(read(&[], 2), Ok(Entries::default()));
}

#[test]
fn names_match_without_case() {
    let name = |text: &[u8]| Name::new(text).unwrap();
    let names = Names::from_rows(vec![(name(b"WNDPROC"), 3), (name(b"WndProc"), 4), (name(b"\x83\x41"), 5)]);
    assert_eq!(names.ordinal(b"wndproc"), Some(3));
    assert_eq!(names.ordinal(b"\x83\x41"), Some(5));
    // ASCII の外のバイトは文字とみなさない (0x41 と 0x61 は二バイト文字の後ろのバイトでも同じになる)。
    assert_eq!(names.ordinal(b"\xA3\x41"), None);
    assert_eq!(names.ordinal(b""), None);
}

#[test]
fn resources_are_named_or_numbered() {
    let resource = |kind, name, start, len| Resource { kind, name, start, len, flags: 0x1C30 };
    let text = |text: &[u8]| Id::Name(Name::new(text).unwrap());
    let mut image = small();
    image.resources = vec![resource(Id::Number(2), text(b"SKI"), 0x4000, 0x10), resource(text(b"DATA"), Id::Number(1), 0x4000, 0x10)];
    let mut file = write(&image, 0);
    assert_eq!(parse(&file), Ok(image));
    // 長さが終わりを越える資源は、ファイルにある分だけになる。始まりが外なら壊れている。
    let table = 0x40 + 0x40 + 8;
    file[table + 12] = 9;
    assert_eq!(parse(&file).unwrap().resources[0].len, 0x10);
    file[table + 11] = 0x05;
    assert_eq!(parse(&file), Err(NeError::Malformed(Defect::Resource)));
}

#[test]
fn chains_that_meet_are_refused() {
    let bad = Err(NeError::Malformed(Defect::RelocationSite));
    let mut contents = [0xFF; 12];
    contents[0] = 6;
    contents[1] = 0;
    let mut taken = vec![false; 12];
    assert_eq!(relocations::chain(&contents, &mut taken, 0, Source::Far), Ok(vec![0, 6]));
    // 別の鎖の途中へ入る、または 1 バイトだけ重なる。
    assert_eq!(relocations::chain(&contents, &mut taken, 9, Source::Offset), bad);
    assert_eq!(relocations::chain(&contents, &mut taken, 4, Source::Offset), Ok(vec![4]));
    // 輪になった鎖。
    contents[6] = 0;
    contents[7] = 0;
    assert_eq!(relocations::chain(&contents, &mut [false; 12], 0, Source::Offset), bad);
    // 終わりを越える場所。
    assert_eq!(relocations::chain(&contents, &mut [false; 12], 10, Source::Far), bad);
    assert_eq!(relocations::chain(&contents, &mut [false; 12], 11, Source::LowByte), bad);
}

#[test]
fn numbers_reach_exactly_the_last_row() {
    let mut image = small();
    let code = Segment { kind: Kind::Code { execute_only: false }, ..image.segments[0].clone() };
    image.segments.insert(0, code);
    image.modules = vec![Name::new(b"KERNEL").unwrap()];
    let second = SegmentNumber(2);
    assert_eq!((second.get(), second.index()), (2, 1));
    image.auto_data = AutoData::Multiple(second);
    let target = Target::Ordinal { module: 0, ordinal: 91 };
    image.segments[0].relocations = vec![Relocation { source: Source::Far, target, additive: true, sites: vec![12] }];
    // SP が 0 でも、自動データでないセグメントのスタックはその位置のまま。
    image.stack = Stack::At(Far { segment: SegmentNumber(1), offset: 0 });
    assert_eq!(parse(&write(&image, 0)), Ok(image));
    // 参照するモジュールは一つだけなので、二つ目は無い。
    let mut image = small();
    image.modules = vec![Name::new(b"KERNEL").unwrap()];
    let target = Target::Ordinal { module: 1, ordinal: 91 };
    image.segments[0].relocations = vec![Relocation { source: Source::Far, target, additive: true, sites: vec![12] }];
    assert_eq!(parse(&write(&image, 0)), Err(NeError::Malformed(Defect::RelocationTarget)));
}
