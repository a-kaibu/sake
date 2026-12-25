//! NE の解析の試験。ファイルの中身 (イメージ) を無作為に作り、仕様の表の並びで書き出したファイルを読み戻す。

use proptest::prelude::*;

use super::*;

/// 書き出すファイルの、組み立て途中のバイト。
#[derive(Default)]
struct Bytes(Vec<u8>);

impl Bytes {
    fn byte(&mut self, value: u8) {
        self.0.push(value);
    }
    fn word(&mut self, value: u16) {
        self.0.extend(value.to_le_bytes());
    }
    fn text(&mut self, text: &[u8]) {
        self.byte(u8::try_from(text.len()).unwrap());
        self.0.extend(text);
    }
    fn len(&self) -> u16 {
        u16::try_from(self.0.len()).unwrap()
    }
}

/// 書き出した表を繋ぐ区画の幅 (16 バイト)。
const SHIFT: u16 = 4;

fn number(at: usize) -> u16 {
    u16::try_from(at).unwrap()
}

/// 足した大きさ。試験でも桁あふれは panic にする。
fn sum<const N: usize>(parts: [usize; N]) -> usize {
    parts.into_iter().reduce(|all, part| all.checked_add(part).unwrap()).unwrap()
}

/// 立っていれば `bit`。
const fn flag(on: bool, bit: u16) -> u16 {
    if on { bit } else { 0 }
}

/// 升 `cells` 個の、`size` バイトずつの大きさ。
fn times(cells: usize, size: usize) -> usize {
    cells.checked_mul(size).unwrap()
}

fn kind_flags(segment: &Segment) -> u16 {
    let kind = match segment.kind {
        Kind::Code { execute_only } => flag(execute_only, 0x80),
        Kind::Data { read_only } => 1 | flag(read_only, 0x80),
    };
    kind | flag(segment.moveable, 0x10) | flag(segment.preload, 0x40) | flag(segment.discardable, 0x1000) | flag(!segment.relocations.is_empty(), 0x100)
}

/// import する名前の表に名前を足し、その位置を返す。
fn import(table: &mut Bytes, name: &Name) -> u16 {
    let at = table.len();
    table.text(name.bytes());
    at
}

fn relocation_row(out: &mut Bytes, imports: &mut Bytes, relocation: &Relocation) {
    out.byte(match relocation.source {
        Source::LowByte => 0,
        Source::Segment => 2,
        Source::Far => 3,
        Source::Offset => 5,
    });
    let (kind, first, second) = match &relocation.target {
        Target::Internal(far) => (0, u16::from(far.segment.get()), far.offset),
        Target::Entry(ordinal) => (0, 0xFF, *ordinal),
        Target::Ordinal { module, ordinal } => (1, number(sum([*module, 1])), *ordinal),
        Target::Named { module, name } => (2, number(sum([*module, 1])), import(imports, name)),
        Target::Coprocessor(kind) => {
            let all = [Coprocessor::Ds, Coprocessor::Ss, Coprocessor::Cs, Coprocessor::Es, Coprocessor::Plain, Coprocessor::Wait];
            (3, number(sum([all.iter().position(|one| one == kind).unwrap(), 1])), 0)
        }
    };
    out.byte(if relocation.additive { kind | 4 } else { kind });
    out.word(relocation.sites[0]);
    out.word(first);
    out.word(second);
}

fn entry_table(entries: &Entries) -> Bytes {
    let mut out = Bytes::default();
    for ordinal in 1..=number(entries.count()) {
        out.byte(1);
        let Some(entry) = entries.get(ordinal) else {
            out.byte(0);
            continue;
        };
        let flags = u8::from(entry.exported) | if entry.shared_data { 2 } else { 0 };
        match entry.place {
            Place::Fixed(far) => {
                out.byte(far.segment.get());
                out.byte(flags);
                out.word(far.offset);
            }
            Place::Moveable(far) => {
                out.byte(0xFF);
                out.byte(flags);
                out.word(0x3FCD);
                out.byte(far.segment.get());
                out.word(far.offset);
            }
            Place::Constant(value) => {
                out.byte(0xFE);
                out.byte(flags);
                out.word(value);
            }
        }
    }
    out.byte(0);
    out
}

/// 資源の表 (種類ごとに一行ずつ) と、その名前。
fn resource_table(listed: &[Resource]) -> Bytes {
    let mut resources = Bytes::default();
    resources.word(SHIFT);
    let names_at = sum([2, times(listed.len(), 20), 2]);
    let mut resource_names = Bytes::default();
    let mut id = |id: &Id| match id {
        Id::Number(value) => value | 0x8000,
        Id::Name(name) => {
            let at = number(sum([names_at, resource_names.0.len()]));
            resource_names.text(name.bytes());
            at
        }
    };
    for resource in listed {
        resources.word(id(&resource.kind));
        resources.word(1);
        resources.0.extend([0; 4]);
        resources.word(number(resource.start >> SHIFT));
        resources.word(number(resource.len >> SHIFT));
        resources.word(resource.flags);
        resources.word(id(&resource.name));
        resources.0.extend([0; 4]);
    }
    resources.word(0);
    resources.0.extend(resource_names.0);
    resources
}

/// イメージを NE のファイルに書く。残る名前は初めの `resident` 行、残りは残らない名前の表へ書く。
fn write(image: &Image, resident: usize) -> Vec<u8> {
    let mut imports = Bytes::default();
    imports.byte(0);
    let modules: Vec<u16> = image.modules.iter().map(|name| import(&mut imports, name)).collect();

    // 内容 (セグメントと再配置)。区画の番号は、頭 (0x4000 バイト) の後ろから数える。
    const HEAD: usize = 0x4000;
    let mut data = Bytes::default();
    let mut rows = Bytes::default();
    let align = |data: &mut Bytes| while !data.0.len().is_multiple_of(16) { data.byte(0xEE) };
    for segment in &image.segments {
        align(&mut data);
        // 後ろの 0 はファイルに書かない。全て 0 なら、内容の無いセグメントにする (再配置があれば書く)。
        let used = segment.contents.iter().rposition(|byte| *byte != 0).map_or(0, |at| sum([at, 1]));
        let used = if segment.relocations.is_empty() { used } else { used.max(1) };
        rows.word(if used == 0 { 0 } else { number(sum([HEAD, data.0.len()]) >> SHIFT) });
        rows.word(number(used & 0xFFFF));
        rows.word(kind_flags(segment));
        rows.word(number(segment.contents.len() & 0xFFFF));
        data.0.extend(&segment.contents[..used]);
        if !segment.relocations.is_empty() {
            data.word(number(segment.relocations.len()));
            for relocation in &segment.relocations {
                relocation_row(&mut data, &mut imports, relocation);
            }
        }
    }

    let resources = resource_table(&image.resources);
    let listed = |first: &[u8], rows: &[(Name, u16)]| {
        let mut out = Bytes::default();
        out.text(first);
        out.word(0);
        for (name, ordinal) in rows {
            out.text(name.bytes());
            out.word(*ordinal);
        }
        out.byte(0);
        out
    };
    let (kept, left) = image.names.rows().split_at(resident);
    let (kept, left) = (listed(image.module.bytes(), kept), listed(b"about", left));
    let entries = entry_table(&image.entries);

    // 表の並び: セグメント、資源、残る名前、モジュール、import する名前、入口、残らない名前。
    let segment_at = 0x40_usize;
    let resource_at = sum([segment_at, rows.0.len()]);
    let resident_at = sum([resource_at, if image.resources.is_empty() { 0 } else { resources.0.len() }]);
    let module_at = sum([resident_at, kept.0.len()]);
    let import_at = sum([module_at, times(modules.len(), 2)]);
    let entry_at = sum([import_at, imports.0.len()]);
    let nonresident_at = sum([0x40, entry_at, entries.0.len()]);

    let mut out = Bytes(vec![0; 0x40]);
    out.0[..2].copy_from_slice(b"MZ");
    out.0[0x3C] = 0x40;
    out.0.extend(b"NE\x05\x0A");
    out.word(number(entry_at));
    out.word(entries.len());
    out.0.extend([1, 2, 3, 4]);
    let (auto_flag, auto_number) = match image.auto_data {
        AutoData::None => (0, 0),
        AutoData::Single(number) => (1, u16::from(number.get())),
        AutoData::Multiple(number) => (2, u16::from(number.get())),
    };
    out.word(auto_flag | flag(image.library, 0x8000) | 0x0300);
    out.word(auto_number);
    out.word(image.heap);
    out.word(image.stack_size);
    let far = |place: Option<Far>| place.map_or((0, 0), |far| (far.offset, u16::from(far.segment.get())));
    let (ip, cs) = far(image.start);
    let (sp, ss) = match image.stack {
        Stack::None => (0, 0),
        Stack::AfterData => (0, auto_number),
        Stack::At(place) => far(Some(place)),
    };
    for value in [ip, cs, sp, ss, number(image.segments.len()), number(modules.len()), left.len(), number(segment_at), number(resource_at), number(resident_at), number(module_at), number(import_at)] {
        out.word(value);
    }
    out.0.extend(u32::from(number(nonresident_at)).to_le_bytes());
    out.word(0);
    out.word(SHIFT);
    out.word(0);
    out.byte(2);
    out.0.extend([0; 7]);
    out.byte(image.expected.minor);
    out.byte(image.expected.major);
    assert_eq!(out.0.len(), 0x80);
    out.0.extend(rows.0);
    if !image.resources.is_empty() {
        out.0.extend(resources.0);
    }
    out.0.extend(kept.0);
    for module in modules {
        out.word(module);
    }
    for table in [imports, entries, left] {
        out.0.extend(table.0);
    }
    assert!(out.0.len() <= HEAD, "表が頭に収まらない: {}", out.0.len());
    out.0.resize(HEAD, 0);
    out.0.extend(data.0);
    out.0
}

fn name() -> impl Strategy<Value = Name> {
    prop::collection::vec(any::<u8>(), 1..12).prop_map(|bytes| Name::new(&bytes).unwrap())
}

fn far(segments: u8) -> impl Strategy<Value = Far> {
    (1..=segments, any::<u16>()).prop_map(|(segment, offset)| Far { segment: SegmentNumber(segment), offset })
}

fn entries(segments: u8) -> impl Strategy<Value = Entries> {
    let place = prop_oneof![far(segments).prop_map(Place::Fixed), far(segments).prop_map(Place::Moveable), any::<u16>().prop_map(Place::Constant)];
    let entry = (place, any::<bool>(), any::<bool>()).prop_map(|(place, exported, shared_data)| Entry { place, exported, shared_data });
    prop::collection::vec(prop::option::of(entry), 0..6).prop_map(Entries::from_slots)
}

/// 相手。入口の無いファイルでは、入口の代わりに中の場所を指す。
fn target(segments: u8, entries: &Entries) -> impl Strategy<Value = Target> + use<> {
    let known: Vec<u16> = (1..=number(entries.count())).filter(|ordinal| entries.get(*ordinal).is_some()).collect();
    prop_oneof![
        far(segments).prop_map(Target::Internal),
        (far(segments), any::<prop::sample::Index>()).prop_map(move |(far, at)| if known.is_empty() { Target::Internal(far) } else { Target::Entry(known[at.index(known.len())]) }),
        (0..2_usize, any::<u16>()).prop_map(|(module, ordinal)| Target::Ordinal { module, ordinal }),
        (0..2_usize, name()).prop_map(|(module, name)| Target::Named { module, name }),
        prop::sample::select(vec![Coprocessor::Ds, Coprocessor::Ss, Coprocessor::Cs, Coprocessor::Es, Coprocessor::Plain, Coprocessor::Wait]).prop_map(Target::Coprocessor),
    ]
}

/// セグメントの内容の 4 バイトの升の数。再配置の場所は升の頭に置くので、重ならない。
const CELLS: usize = 24;

fn segment(segments: u8, entries: &Entries) -> impl Strategy<Value = Segment> + use<> {
    let source = prop::sample::select(vec![Source::LowByte, Source::Segment, Source::Far, Source::Offset]);
    let rows = prop::collection::vec((source, target(segments, entries), any::<bool>(), 1..5_usize), 0..5);
    let order = Just((0..CELLS).collect::<Vec<usize>>()).prop_shuffle();
    let contents = prop_oneof![4 => prop::collection::vec(any::<u8>(), CELLS * 4..CELLS * 4 + 9), 1 => Just(vec![0; CELLS * 4]), 1 => Just(vec![7; 0x1_0000])];
    (any::<[bool; 5]>(), contents, rows, order).prop_map(|([data, restricted, moveable, preload, discardable], mut contents, rows, order)| {
        let mut cells = order.into_iter().map(|cell| number(times(cell, 4)));
        let mut relocations = Vec::new();
        for (source, target, additive, len) in rows {
            let single = additive || matches!(target, Target::Coprocessor(_));
            let sites: Vec<u16> = cells.by_ref().take(if single { 1 } else { len }).collect();
            if !single {
                let links = sites.iter().skip(1).copied().chain([0xFFFF]);
                for (site, next) in sites.iter().zip(links) {
                    contents[usize::from(*site)..][..2].copy_from_slice(&next.to_le_bytes());
                }
            }
            relocations.push(Relocation { source, target, additive, sites });
        }
        let kind = if data { Kind::Data { read_only: restricted } } else { Kind::Code { execute_only: restricted } };
        Segment { kind, moveable, preload, discardable, contents, relocations }
    })
}

fn id() -> impl Strategy<Value = Id> {
    prop_oneof![(0..0x8000_u16).prop_map(Id::Number), name().prop_map(Id::Name)]
}

fn image() -> impl Strategy<Value = Image> {
    (1..5_u8).prop_flat_map(|count| (Just(count), entries(count))).prop_flat_map(|(count, entries)| {
        let segments = prop::collection::vec(segment(count, &entries), usize::from(count));
        let resource = (id(), id(), 0..0x40_usize, 0..0x40_usize, any::<u16>()).prop_map(|(kind, name, start, len, flags)| Resource { kind, name, start: times(start, 16), len: times(len, 16), flags });
        let names = prop::collection::vec((name(), any::<u16>()), 0..6);
        let numbers = (any::<bool>(), any::<u16>(), any::<u16>(), any::<u8>(), any::<u8>());
        let places = (prop::option::of(far(count)), prop::option::of(far(count)), 1..=count, 0..3_u8);
        (Just(entries), segments, prop::collection::vec(resource, 0..4), names, numbers, places, (name(), name(), name()))
    }).prop_map(|(entries, segments, resources, rows, (library, heap, stack_size, major, minor), (start, stack, auto, owner), (module, first, second))| {
        let auto = SegmentNumber(auto);
        let auto_data = match (segments[auto.index()].kind, owner) {
            (Kind::Data { .. }, 1) => AutoData::Single(auto),
            (Kind::Data { .. }, 2) => AutoData::Multiple(auto),
            _ => AutoData::None,
        };
        let stack = match stack {
            None => Stack::None,
            Some(_) if auto_data != AutoData::None && stack_size % 2 == 0 => Stack::AfterData,
            Some(place) => Stack::At(Far { offset: place.offset | 1, ..place }),
        };
        Image {
            library,
            segments,
            auto_data,
            heap,
            stack_size,
            start,
            stack,
            expected: Version { major, minor },
            module,
            names: Names::from_rows(rows),
            entries,
            modules: vec![first, second],
            resources,
        }
    })
}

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
