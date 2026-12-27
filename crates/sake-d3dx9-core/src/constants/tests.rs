use proptest::collection::vec;
use proptest::prelude::*;

use super::*;

/// 名前が `names` の順の、float4 の定数の表。
fn table(names: &[String], elements: u16) -> Vec<u8> {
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
