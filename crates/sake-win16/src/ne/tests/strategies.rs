//! 試験の `Image` を作る戦略。

use proptest::prelude::*;

use super::super::*;
use super::writer::{number, times};

pub(super) fn name() -> impl Strategy<Value = Name> {
    prop::collection::vec(any::<u8>(), 1..12).prop_map(|bytes| Name::new(&bytes).unwrap())
}

pub(super) fn far(segments: u8) -> impl Strategy<Value = Far> {
    (1..=segments, any::<u16>()).prop_map(|(segment, offset)| Far { segment: SegmentNumber(segment), offset })
}

pub(super) fn entries(segments: u8) -> impl Strategy<Value = Entries> {
    let place = prop_oneof![far(segments).prop_map(Place::Fixed), far(segments).prop_map(Place::Moveable), any::<u16>().prop_map(Place::Constant)];
    let entry = (place, any::<bool>(), any::<bool>()).prop_map(|(place, exported, shared_data)| Entry { place, exported, shared_data });
    prop::collection::vec(prop::option::of(entry), 0..6).prop_map(Entries::from_slots)
}

/// 相手。入口の無いファイルでは、入口の代わりに中の場所を指す。
pub(super) fn target(segments: u8, entries: &Entries) -> impl Strategy<Value = Target> + use<> {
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
pub(super) const CELLS: usize = 24;

pub(super) fn segment(segments: u8, entries: &Entries) -> impl Strategy<Value = Segment> + use<> {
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

pub(super) fn id() -> impl Strategy<Value = Id> {
    prop_oneof![(0..0x8000_u16).prop_map(Id::Number), name().prop_map(Id::Name)]
}

pub(super) fn image() -> impl Strategy<Value = Image> {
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
