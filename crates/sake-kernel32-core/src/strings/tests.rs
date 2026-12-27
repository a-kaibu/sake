use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_winapi::args::{Ansi, Capacity, FromArg, TextIn, TextOut, Wide};
use sake_winapi::guest::Guest;

use super::{lstrcat_a, lstrcat_w, lstrcpy_a, lstrcpy_w, lstrcpyn_a, lstrcpyn_w, lstrlen_a, lstrlen_w};
use crate::testing::process;

/// 読み元の番地と、書き先の番地と、書き先の先の書けない番地。
const FROM: u32 = 0x1000;
const TO: u32 = 0x2000;
const ROOM: u32 = 64;

/// 32 ビットの数を長さにする。
fn size(number: u32) -> usize {
    usize::try_from(number).unwrap()
}

/// `FROM` に `source`、`TO` から `ROOM` バイトを `fill` で埋めたメモリ。
fn memory(source: &[u8], fill: u8) -> BTreeMap<u32, u8> {
    let mut memory = BTreeMap::new();
    for (at, byte) in (FROM..).zip(source) {
        memory.insert(at, *byte);
    }
    for at in (TO..).take(size(ROOM)) {
        memory.insert(at, fill);
    }
    memory
}

fn read(memory: &BTreeMap<u32, u8>, at: u32, len: usize) -> Vec<u8> {
    (at..).take(len).map(|at| *memory.get(&at).unwrap()).collect()
}

/// 0 を含まないバイトの列と、その終わりの 0。
fn terminated(text: &[u8]) -> Vec<u8> {
    text.iter().copied().chain([0]).collect()
}

proptest! {
    #[test]
    fn a_copy_stops_where_it_cannot_write(text in proptest::collection::vec(1u8.., 0..80), room in 0..ROOM) {
        let (_kernel, id) = process();
        let mut bytes = memory(&terminated(&text), 0xEE);
        let to = TO.saturating_add(ROOM.saturating_sub(room));
        let answer = lstrcpy_a(Guest::new(&mut bytes, id), (TextOut::from_arg(to), TextIn::from_arg(FROM))).unwrap();
        let whole = terminated(&text);
        let written = whole.len().min(size(room));
        prop_assert_eq!(answer.value, if written == whole.len() { to } else { 0 });
        prop_assert_eq!(read(&bytes, to, written), whole[..written].to_vec());
    }

    #[test]
    fn a_counted_copy_ends_with_zero(text in proptest::collection::vec(1u8.., 0..24), count in 0u32..16, wide in any::<bool>()) {
        let (_kernel, id) = process();
        let unit = if wide { 2 } else { 1 };
        let source: Vec<u8> = text.iter().flat_map(|&byte| vec![byte; unit]).chain(vec![0; unit]).collect();
        let mut bytes = memory(&source, 0xEE);
        let guest = Guest::new(&mut bytes, id);
        let answer = if wide {
            lstrcpyn_w(guest, (TextOut::<Wide>::from_arg(TO), TextIn::from_arg(FROM), Capacity(count)))
        } else {
            lstrcpyn_a(guest, (TextOut::<Ansi>::from_arg(TO), TextIn::from_arg(FROM), Capacity(count)))
        };
        prop_assert_eq!(answer.unwrap().value, TO);
        let copied = text.len().min(size(count.saturating_sub(1))).saturating_mul(unit);
        let mut expected = source[..copied].to_vec();
        if count > 0 {
            expected.extend(vec![0; unit]);
        }
        expected.resize(40, 0xEE);
        prop_assert_eq!(read(&bytes, TO, 40), expected);
    }

    #[test]
    fn a_wide_copy_keeps_the_units(units in proptest::collection::vec(1u16.., 0..24)) {
        let (_kernel, id) = process();
        let source: Vec<u8> = units.iter().copied().chain([0]).flat_map(u16::to_le_bytes).collect();
        let mut bytes = memory(&source, 0xEE);
        let answer = lstrcpy_w(Guest::new(&mut bytes, id), (TextOut::from_arg(TO), TextIn::from_arg(FROM))).unwrap();
        prop_assert_eq!(answer.value, TO);
        prop_assert_eq!(read(&bytes, TO, source.len()), source);
    }

    #[test]
    fn a_wide_append_keeps_the_units(head in proptest::collection::vec(1u16.., 0..16), tail in proptest::collection::vec(1u16.., 0..16)) {
        let (_kernel, id) = process();
        let wide = |units: &[u16]| -> Vec<u8> { units.iter().copied().chain([0]).flat_map(u16::to_le_bytes).collect() };
        let mut bytes = memory(&wide(&tail), 0xEE);
        for (at, byte) in (TO..).zip(wide(&head)) {
            bytes.insert(at, byte);
        }
        let answer = lstrcat_w(Guest::new(&mut bytes, id), (TextOut::from_arg(TO), TextIn::from_arg(FROM))).unwrap();
        prop_assert_eq!(answer.value, TO);
        let joined = wide(&[head, tail].concat());
        prop_assert_eq!(read(&bytes, TO, joined.len()), joined);
    }

    #[test]
    fn lengths_count_units(units in proptest::collection::vec(1u16.., 0..24), cut in 0usize..60) {
        let (_kernel, id) = process();
        let mut source: Vec<u8> = units.iter().copied().chain([0]).flat_map(u16::to_le_bytes).collect();
        let whole = source.len();
        source.truncate(cut);
        let mut bytes = memory(&source, 0xEE);
        let wide = lstrlen_w(Guest::new(&mut bytes, id), (TextIn::from_arg(FROM),)).unwrap();
        prop_assert_eq!(wide.value, if cut >= whole { u32::try_from(units.len()).unwrap() } else { 0 });
        let mut narrow = memory(&terminated(&vec![b'a'; units.len()]), 0xEE);
        let narrow = lstrlen_a(Guest::new(&mut narrow, id), (TextIn::from_arg(FROM),)).unwrap();
        prop_assert_eq!(narrow.value, u32::try_from(units.len()).unwrap());
    }

    #[test]
    fn an_append_writes_nothing_from_an_unreadable_source(head in proptest::collection::vec(1u8.., 0..16), tail in proptest::collection::vec(1u8.., 0..16), readable in any::<bool>()) {
        let (_kernel, id) = process();
        let source = if readable { terminated(&tail) } else { tail.clone() };
        let mut bytes = memory(&source, 0xEE);
        for (at, byte) in (TO..).zip(terminated(&head)) {
            bytes.insert(at, byte);
        }
        let before = read(&bytes, TO, 40);
        let answer = lstrcat_a(Guest::new(&mut bytes, id), (TextOut::from_arg(TO), TextIn::from_arg(FROM))).unwrap();
        if readable {
            prop_assert_eq!(answer.value, TO);
            let joined = terminated(&[head, tail].concat());
            prop_assert_eq!(read(&bytes, TO, joined.len()), joined);
        } else {
            prop_assert_eq!(answer.value, 0);
            prop_assert_eq!(read(&bytes, TO, 40), before);
        }
    }
}
