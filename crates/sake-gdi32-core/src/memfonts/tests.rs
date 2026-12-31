use proptest::prelude::*;
use sake_winapi::args::{DataLength, Reserved};
use sake_winapi::guest::{Guest, Va};

use super::*;
use crate::palette::model::{Bytes, process, put};

const AT: u32 = 0x1000;
const COUNT: u32 = 0x8000;

proptest! {
    /// TrueType でないバイト列は登録せず、NULL と大きさ 0 は NULL を返す。外すものが無ければ FALSE。
    #[test]
    fn bad_fonts_are_not_registered(bytes in proptest::collection::vec(any::<u8>(), 1..64), handle in any::<u32>()) {
        let (mut registry, mut memory) = (Registry::default(), Bytes::default());
        put(&mut memory, AT, &bytes);
        let size = DataLength(u32::try_from(bytes.len()).expect("数"));
        let add = |registry: &mut Registry, memory: &mut Bytes, at: u32, size: DataLength| {
            add_font_mem_resource_ex(Registering { registry, guest: Guest::new(memory, process()) }, (Va::new(at), size, Reserved(0), Va::new(COUNT)))
        };
        prop_assert_eq!(add(&mut registry, &mut memory, 0, size).ok(), Some(Answer::new(0)));
        prop_assert_eq!(add(&mut registry, &mut memory, AT, DataLength(0)).ok(), Some(Answer::new(0)));
        prop_assert!(add(&mut registry, &mut memory, AT, size).is_err());
        prop_assert!(registry.iter().next().is_none());
        let removed = remove_font_mem_resource_ex(Registering { registry: &mut registry, guest: Guest::new(&mut memory, process()) }, (Hgdi(handle),));
        prop_assert_eq!(removed.ok(), Some(Answer::new(0)));
        prop_assert!(registry.get(handle).is_none());
        prop_assert!(!registry.remove_source(&Source::Memory));
    }

    /// 登録の番号は 1 から順に増え、数は cp932 のカバレッジがあれば 2、なければ 1。外すと次の登録が残る。
    #[test]
    fn registrations_are_numbered(cp932 in any::<bool>(), copies in 2u32..5) {
        let (mut registry, mut memory) = (Registry::default(), Bytes::default());
        let bytes = smallest_font(cp932);
        put(&mut memory, AT, &bytes);
        put(&mut memory, COUNT, &[0; 4]);
        let size = DataLength(u32::try_from(bytes.len()).expect("数"));
        for wanted in 1..=copies {
            let lent = Registering { registry: &mut registry, guest: Guest::new(&mut memory, process()) };
            let added = add_font_mem_resource_ex(lent, (Va::new(AT), size, Reserved(0), Va::new(COUNT)));
            prop_assert_eq!(added.ok(), Some(Answer::new(wanted)));
        }
        prop_assert_eq!(memory.get(&COUNT).copied(), Some(if cp932 { 2 } else { 1 }));
        prop_assert_eq!(registry.get(1).map(|registered| face_count(&registered.ttf)), Some(if cp932 { 2 } else { 1 }));
        let lent = Registering { registry: &mut registry, guest: Guest::new(&mut memory, process()) };
        prop_assert_eq!(remove_font_mem_resource_ex(lent, (Hgdi(1),)).ok(), Some(Answer::new(1)));
        prop_assert!(registry.get(1).is_none() && registry.get(2).is_some());
        let parsed = ttf::parse(&bytes).expect("読めるフォント");
        prop_assert_eq!(registry.register(Source::Memory, parsed, &bytes), copies.saturating_add(1));
    }
}

/// グリフの無い最も小さいフォント: head・maxp・loca・glyf と、`cp932` ならその印を持つ OS/2。
pub(crate) fn smallest_font(cp932: bool) -> Vec<u8> {
    let mut head = vec![0u8; 54];
    head.splice(12..16, 0x5F0F_3CF5u32.to_be_bytes());
    head.splice(18..20, 1000u16.to_be_bytes());
    let mut os2 = vec![0u8; 86];
    os2.splice(78..82, if cp932 { 0x0002_0000u32 } else { 0 }.to_be_bytes());
    let tables: [(&[u8; 4], Vec<u8>); 5] = [(b"head", head), (b"maxp", vec![0; 6]), (b"loca", vec![0; 2]), (b"glyf", Vec::new()), (b"OS/2", os2)];
    let mut directory = [0x0001_0000u32.to_be_bytes().as_slice(), &[0, 5, 0, 0, 0, 0, 0, 0]].concat();
    let mut body = Vec::new();
    for (tag, table) in tables {
        let offset = u32::try_from(12usize.saturating_add(5 * 16).saturating_add(body.len())).expect("数");
        let length = u32::try_from(table.len()).expect("数");
        directory.extend([*tag, [0; 4], offset.to_be_bytes(), length.to_be_bytes()].concat());
        body.extend(table);
    }
    directory.extend(body);
    directory
}
