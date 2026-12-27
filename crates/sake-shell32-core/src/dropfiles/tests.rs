//! 落とされたファイルの一覧の性質。

use proptest::prelude::*;

use super::{Found, HEADER, List, Stop, Text, find, lay};

/// 名前の並びを置いた後の中身。
fn memory(names: &[Vec<u16>], wide: bool) -> Vec<u8> {
    let units = names.iter().flat_map(|name| name.iter().copied().chain([0])).chain([0]);
    if wide { units.flat_map(u16::to_le_bytes).collect() } else { units.map(|unit| unit.to_le_bytes()[0]).collect() }
}

proptest! {
    /// 書いた一覧は、番号ごとに同じ名前が引け、数は 0xFFFFFFFF でだけ返る。
    #[test]
    fn a_written_list_reads_back(names in prop::collection::vec(prop::collection::vec(1..=255_u16, 1..8), 0..5), wide: bool, index in prop_oneof![0..6_u32, Just(u32::MAX)], at in 0..0x1000_u32, offset in 20..64_u32) {
        let held = memory(&names, wide);
        let mut header = [0; HEADER];
        header[..4].copy_from_slice(&offset.to_le_bytes());
        header[16..].copy_from_slice(&u32::from(wide).to_le_bytes());
        let list = List::new(at, header);
        prop_assert_eq!((list.files, list.wide, list.nonclient), (at.checked_add(offset).unwrap(), wide, false));
        let found = find(list, index, |address, two| {
            let from = usize::try_from(address.checked_sub(list.files).ok_or(())?).map_err(|_| ())?;
            let low = *held.get(from).ok_or(())?;
            let high = if two { *held.get(from.checked_add(1).ok_or(())?).ok_or(())? } else { 0 };
            Ok::<u16, ()>(u16::from_le_bytes([low, high]))
        });
        let expected = match usize::try_from(index).ok().and_then(|index| names.get(index)) {
            Some(name) if wide => Found::Name(Text::Wide(name.clone())),
            Some(name) => Found::Name(Text::Ansi(name.iter().map(|unit| unit.to_le_bytes()[0]).collect())),
            None => Found::Without(if index == u32::MAX { u32::try_from(names.len()).unwrap() } else { 0 }),
        };
        prop_assert_eq!(found, Ok::<Found, Stop<()>>(expected));
    }

    /// 入れ物には名前の初めと 0 が入り、入れ物を越えない。
    #[test]
    fn a_name_is_cut_to_the_room(name in prop::collection::vec(1..=255_u8, 0..12), room in 0..16_u32, buffer: bool) {
        let length = u32::try_from(name.len()).unwrap();
        let laid = lay(&Text::Ansi(name.clone()), room, buffer).unwrap();
        if !buffer || room == 0 {
            prop_assert_eq!((laid.value, laid.bytes.len(), laid.cut), (length, 0, false));
        } else {
            prop_assert!(laid.value < room && laid.value <= length);
            prop_assert_eq!(laid.cut, length >= room);
            let kept = usize::try_from(laid.value).unwrap();
            prop_assert_eq!(&laid.bytes[..kept], &name[..kept]);
            prop_assert_eq!(&laid.bytes[kept..], &[0]);
        }
    }
}
