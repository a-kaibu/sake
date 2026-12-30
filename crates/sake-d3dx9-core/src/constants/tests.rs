use proptest::collection::vec;
use proptest::prelude::*;

use super::write::{Cell, ENTRY, Kind, Layout, Pointed, Source, convert, planned, pointed, staged, whole_words};
use super::*;

/// 名前が `names` の順の、float4 の定数の表。
pub(crate) fn table(names: &[String], elements: u16) -> Vec<u8> {
    let mut data = vec![0u8; 28];
    let put = |data: &mut Vec<u8>, at: usize, value: u32| {
        if let Some(to) = data.get_mut(at..).and_then(|rest| rest.first_chunk_mut::<4>()) {
            *to = value.to_le_bytes();
        }
    };
    let shape = u32::try_from(data.len()).unwrap_or(0);
    for half in [1u16, 3, 1, 4, elements, 0, 0, 0] {
        data.extend_from_slice(&half.to_le_bytes());
    }
    let starts: Vec<u32> = names
        .iter()
        .map(|name| {
            let at = u32::try_from(data.len()).unwrap_or(0);
            data.extend_from_slice(name.as_bytes());
            data.push(0);
            at
        })
        .collect();
    let infos = data.len();
    for (number, at) in starts.iter().enumerate() {
        data.extend_from_slice(&at.to_le_bytes());
        for half in [2u16, u16::try_from(number).unwrap_or(0), elements, 0] {
            data.extend_from_slice(&half.to_le_bytes());
        }
        data.extend_from_slice(&shape.to_le_bytes());
        data.extend_from_slice(&[0; 4]);
    }
    put(&mut data, 0, 28);
    put(&mut data, 12, u32::try_from(names.len()).unwrap_or(0));
    put(&mut data, 16, u32::try_from(infos).unwrap_or(0));
    data
}

#[test]
fn names_stop_at_the_zero() {
    assert_eq!(name(b"ab\0cd", 0), Some(b"ab".as_slice()));
    assert_eq!(name(b"ab\0cd", 3), None);
    assert_eq!(name(b"ab", 9), None);
}

proptest! {
    #[test]
    fn values_are_counted_in_words(count in 0u32..0x1000, inside in 0u32..16) {
        let source = |layout| Source { kind: None, layout, gathered: false };
        prop_assert_eq!(source(Layout::Dense).words(count), count);
        prop_assert_eq!(source(Layout::Lanes).words(count), count.saturating_mul(4));
        prop_assert_eq!(source(Layout::Blocks).words(count), count.saturating_mul(16));
        prop_assert_eq!(whole_words(count.saturating_mul(4).saturating_add(inside % 4)), count);
        prop_assert_eq!(pointed(count.saturating_mul(16).saturating_add(inside)), Pointed { matrix: count, word: inside });
    }

    #[test]
    fn staged_words_follow_the_calls(lengths in vec(0usize..64, 0..8)) {
        let made = staged(&lengths);
        prop_assert!(made.is_some());
        let Some(made) = made else { return Ok(()) };
        let mut at = u32::try_from(lengths.len()).unwrap_or(0).saturating_mul(ENTRY);
        for (&length, &offset) in lengths.iter().zip(&made.offsets) {
            prop_assert_eq!(offset, at);
            at = at.saturating_add(u32::try_from(length).unwrap_or(0).saturating_mul(4));
        }
        prop_assert_eq!(made.size, at);
    }

    #[test]
    fn presets_follow_the_table(elements in 1u16..6, default in 0u32..4) {
        let data = table(&["a".to_owned()], elements);
        let made = read(&data);
        prop_assert!(made.is_ok());
        let Ok(mut made) = made else { return Ok(()) };
        for constant in &mut made.constants {
            constant.default = default;
        }
        let presets = made.presets();
        prop_assert_eq!(presets.len(), usize::from(default != 0));
        prop_assert!(presets.iter().all(|preset| preset.set == Kind::Float && preset.offset == default));
        made.version = 0xFFFE_0300;
        prop_assert!(made.vertex());
        made.version = 0xFFFF_0300;
        prop_assert!(!made.vertex());
    }

    #[test]
    fn words_convert_between_kinds(word in any::<u32>(), whole in -0x0100_0000i32..0x0100_0000) {
        for kind in [Kind::Bool, Kind::Int, Kind::Float] {
            prop_assert_eq!(convert(word, kind, kind), word);
        }
        prop_assert_eq!(convert(word, Kind::Int, Kind::Bool), u32::from(word != 0));
        prop_assert_eq!(convert(word, Kind::Float, Kind::Bool), u32::from(word & 0x7FFF_FFFF != 0));
        let float = convert(whole.cast_unsigned(), Kind::Int, Kind::Float);
        prop_assert_eq!(convert(float, Kind::Float, Kind::Int), whole.cast_unsigned());
        prop_assert_eq!(convert(f32::NAN.to_bits(), Kind::Float, Kind::Int), 0x8000_0000);
    }

    #[test]
    fn dense_floats_fill_registers(elements in 1u16..6, words in 0u32..40) {
        let data = table(&["a".to_owned()], elements);
        let made = read(&data);
        prop_assert!(made.is_ok());
        let Ok(made) = made else { return Ok(()) };
        let source = Source { kind: Some(Kind::Float), layout: Layout::Dense, gathered: false };
        let writes = planned(&made, 0, source, words);
        let count = (words / 4).min(u32::from(elements));
        prop_assert_eq!(writes.as_ref().map(|writes| writes.iter().map(|write| (write.set, write.count)).collect::<Vec<_>>()), Ok(vec![(Kind::Float, count)]));
        for write in writes.iter().flatten() {
            prop_assert_eq!(write.direct(), (count != 0).then_some(0));
            for (number, cell) in (0u32..).zip(&write.cells) {
                prop_assert_eq!(cell.word(number), number);
            }
        }
    }

    #[test]
    fn writes_stay_inside_the_constant(elements in 1u16..6, words in 0u32..200, layout in 0usize..4, gathered in any::<bool>()) {
        let data = table(&["a".to_owned()], elements);
        let made = read(&data);
        prop_assert!(made.is_ok());
        let Ok(made) = made else { return Ok(()) };
        let layouts = [Layout::Dense, Layout::Lanes, Layout::Blocks, Layout::Transposed];
        let layout = layouts.get(layout).copied();
        prop_assert!(layout.is_some());
        let Some(layout) = layout else { return Ok(()) };
        let writes = planned(&made, 0, Source { kind: Some(Kind::Int), layout, gathered }, words);
        for write in writes.iter().flatten() {
            prop_assert!(write.count <= made.constants.first().map_or(0, |constant| constant.registers));
            prop_assert_eq!(write.cells.len(), usize::try_from(write.count.saturating_mul(4)).unwrap_or(usize::MAX));
            let inside = write.cells.iter().all(|cell| match *cell {
                Cell::Take { at, .. } => at < words,
                Cell::Fill(_) => true,
            });
            prop_assert!(inside);
        }
    }

    #[test]
    fn numbers_wrap(value in any::<u32>(), before in 0usize..3, after in 0usize..3) {
        let spaced = format!("{}{value}{}", " ".repeat(before), " ".repeat(after));
        prop_assert_eq!(number(spaced.as_bytes()), Some(value));
        let past = format!("{}", u64::from(value).saturating_add(1 << 32));
        prop_assert_eq!(number(past.as_bytes()), Some(value));
        let signed = format!("+{value}");
        prop_assert_eq!(number(signed.as_bytes()), None);
    }

    #[test]
    fn spaces_before_brackets_are_skipped(name in "[a-z]{1,5}", spaces in 1usize..3) {
        let data = table(std::slice::from_ref(&name), 3);
        let made = read(&data);
        prop_assert!(made.is_ok());
        let Ok(made) = made else { return Ok(()) };
        let pad = " ".repeat(spaces);
        prop_assert_eq!(made.find(&data, None, format!("{name}{pad}[1]").as_bytes()), made.find(&data, None, format!("{name}[1]").as_bytes()));
        prop_assert_eq!(made.find(&data, None, format!("{name}{pad}").as_bytes()), Err(Unmeasured));
        prop_assert_eq!(made.find(&data, None, format!("{pad}{name}").as_bytes()), Err(Unmeasured));
    }

    #[test]
    fn descriptions_point_into_the_copy(mut names in vec("[a-z]{1,4}", 1..4), buffer in any::<u32>()) {
        names.sort();
        names.dedup();
        let data = table(&names, 1);
        let made = read(&data);
        prop_assert!(made.is_ok());
        for constant in made.iter().flat_map(|made| &made.constants) {
            let words = constant.described(buffer);
            prop_assert_eq!(words.first().copied(), Some(buffer.wrapping_add(constant.name)));
            prop_assert_eq!(words.last().copied(), Some(0));
        }
    }

    #[test]
    fn handles_number_the_block(handles in any::<u32>(), count in 0u32..100, past in 0u32..200) {
        let value = handles.wrapping_add(past);
        let expected = (past < count && handles.checked_add(past).is_some()).then_some(past);
        let made = Handles { first: handles, count }.number(value);
        prop_assert_eq!(made.map(u32::try_from), expected.map(Ok));
    }

    #[test]
    fn any_bytes_are_read_or_refused(data in vec(any::<u8>(), 0..200), path in vec(any::<u8>(), 0..12)) {
        if let Ok(made) = read(&data) {
            let found = made.find(&data, None, &path);
            prop_assert!(found.ok().flatten().is_none_or(|at| at < made.constants.len()));
        }
    }

    #[test]
    fn sorted_names_are_found(mut names in vec("[a-zA-Z_]{1,6}", 1..12), elements in 1u16..4, extra in 0u32..6) {
        names.sort();
        names.dedup();
        let data = table(&names, elements);
        let made = read(&data);
        prop_assert!(made.is_ok());
        let Ok(made) = made else { return Ok(()) };
        for (number, wanted) in (0u32..).zip(&names) {
            let at = made.child(None, number);
            prop_assert!(at.is_some());
            prop_assert_eq!(made.find(&data, None, wanted.as_bytes()), Ok(at));
            let Some(at) = at else { continue };
            let element = format!("{wanted}[{extra}]");
            prop_assert_eq!(made.find(&data, None, element.as_bytes()), Ok(made.item(at, extra)));
            prop_assert_eq!(made.item(at, extra).is_some(), extra < u32::from(elements));
        }
        prop_assert_eq!(made.child(None, u32::try_from(names.len()).unwrap_or(u32::MAX)), None);
        prop_assert_eq!(made.find(&data, None, b"0"), Ok(None));
    }
}
