//! 結び付けの試験。

use super::{LinkError, Symbol, link};
use crate::fixup::Address;
use crate::ne::{AutoData, Coprocessor, Entries, Entry, Far, Image, Kind, Name, Names, Place, Relocation, Segment, SegmentNumber, Source, Stack, Target, Version};
use crate::selector::{Block, Selector, Selectors, Usage};
use core::num::NonZeroU32;

fn far(segment: u16, offset: u16) -> Far {
    Far { segment: SegmentNumber::new(segment, 2).unwrap(), offset }
}

fn name(text: &[u8]) -> Name {
    Name::new(text).unwrap()
}

/// 0x27 と 0x2F。
fn selectors() -> Vec<Selector> {
    let mut table = Selectors::default();
    let block = Block::new(0x1000, NonZeroU32::MIN, Usage::Data).unwrap();
    (0..2).map(|_| table.place(block).unwrap()).collect()
}

/// コードとデータの二つのセグメントのイメージ。
fn image(contents: [Vec<u8>; 2], targets: Vec<(Source, Target)>, entries: Vec<Option<Entry>>, auto_data: AutoData) -> Image {
    let relocations = targets.into_iter().zip((0_u16..).step_by(4)).map(|((source, target), at)| Relocation { source, target, additive: false, sites: vec![at] }).collect();
    let [code, data] = contents;
    let segment = |kind, contents, relocations| Segment { kind, moveable: true, preload: true, discardable: false, contents, relocations };
    Image {
        library: matches!(auto_data, AutoData::Single(_)),
        segments: vec![segment(Kind::Code { execute_only: false }, code, Vec::new()), segment(Kind::Data { read_only: false }, data, relocations)],
        auto_data,
        heap: 0,
        stack_size: 0,
        start: None,
        stack: Stack::None,
        expected: Version { major: 3, minor: 10 },
        module: name(b"LINKED"),
        names: Names::default(),
        entries: Entries::from_slots(entries),
        modules: vec![name(b"KERNEL"), name(b"USER")],
        resources: Vec::new(),
    }
}

/// 外を頼らないイメージの結び付け。
fn alone(image: &mut Image) -> Result<(), LinkError<()>> {
    link(image, &selectors(), |_, _| Err(()))
}

#[test]
fn every_kind_of_target_is_written() {
    let entry = |place| Some(Entry { place, exported: false, shared_data: false });
    let targets = vec![
        (Source::Far, Target::Internal(far(1, 0x1234))),
        (Source::Far, Target::Entry(2)),
        (Source::Far, Target::Entry(3)),
        (Source::Far, Target::Ordinal { module: 0, ordinal: 91 }),
        (Source::Far, Target::Named { module: 1, name: name(b"GETDC") }),
        (Source::Offset, Target::Coprocessor(Coprocessor::Wait)),
        (Source::Segment, Target::Internal(far(2, 9))),
    ];
    let entries = vec![None, entry(Place::Moveable(far(2, 0x5678))), entry(Place::Constant(8))];
    let mut made = image([vec![0; 4], vec![0xEE; 28]], targets, entries, AutoData::None);
    let mut asked = Vec::new();
    let linked = link(&mut made, &selectors(), |module, symbol| {
        let (selector, offset) = match symbol {
            Symbol::Ordinal(ordinal) => (0xA1A0, ordinal),
            Symbol::Named(named) => (0xB1B0, u16::from(named.matches(b"GetDC"))),
        };
        asked.push(module.clone());
        Ok::<_, ()>(Address { selector, offset })
    });
    assert_eq!((linked, asked), (Ok(()), vec![name(b"KERNEL"), name(b"USER")]));
    let wanted = [[0x34, 0x12, 0x27, 0], [0x78, 0x56, 0x2F, 0], [8, 0, 0, 0], [91, 0, 0xA0, 0xA1], [1, 0, 0xB0, 0xB1], [0xEE; 4], [0x2F, 0, 0xEE, 0xEE]];
    assert_eq!(made.segments[1].contents, wanted.concat());
}

#[test]
fn exported_functions_load_the_right_data() {
    let (push, load, other) = ([0x1E, 0x58, 0x90], [0x8C, 0xD8, 0x90], [0x1E, 0x58, 0x91]);
    let code = [push, load, other, push, push].concat();
    let entry = |segment, offset, exported, shared_data| Some(Entry { place: Place::Moveable(far(segment, offset)), exported, shared_data });
    // 外へ見せる四つ (最後は自動データを使わない)、見せない一つ、データの中の一つ、終わりにかかる一つ、定数。
    let entries = vec![entry(1, 0, true, true), entry(1, 3, true, true), entry(1, 6, true, true), entry(1, 9, true, false), entry(1, 12, false, true), None, entry(2, 0, true, true), entry(1, 13, true, true), Some(Entry { place: Place::Constant(0), exported: true, shared_data: true })];
    let heads = |auto_data| {
        let mut made = image([code.clone(), push.to_vec()], Vec::new(), entries.clone(), auto_data);
        assert_eq!(alone(&mut made), Ok(()));
        assert_eq!(made.segments[1].contents, push);
        made.segments[0].contents.clone()
    };
    let (nops, own) = ([0x90; 3], [0xB8, 0x2F, 0]);
    assert_eq!(heads(AutoData::Multiple(far(2, 0).segment)), [nops, nops, other, nops, push].concat());
    assert_eq!(heads(AutoData::Single(far(2, 0).segment)), [own, own, other, push, push].concat());
    assert_eq!(heads(AutoData::None), code);
}

#[test]
fn what_cannot_be_linked_is_named() {
    let with = |target| image([Vec::new(), vec![0; 4]], vec![(Source::Far, target)], Vec::new(), AutoData::None);
    assert_eq!(alone(&mut with(Target::Entry(1))), Err(LinkError::Missing));
    assert_eq!(alone(&mut with(Target::Ordinal { module: 2, ordinal: 1 })), Err(LinkError::Missing));
    assert_eq!(alone(&mut with(Target::Ordinal { module: 1, ordinal: 1 })), Err(LinkError::Import(())));
    let mut made = with(Target::Internal(far(1, 0)));
    assert_eq!(link(&mut made, &selectors()[..1], |_, _| Err(())), Err(LinkError::Selectors));
    made.segments[1].contents.truncate(3);
    assert_eq!(alone(&mut made), Err(LinkError::Site));
}
