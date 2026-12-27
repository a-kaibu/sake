use core::num::NonZeroU32;

use kome::{InstanceId, ProcessId};
use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_winapi::args::{ComObject, DataLength, Index};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::Answer;

use super::*;

const NAME: u32 = 0x1000;
const OUT: u32 = 0x2000;

/// 文字列を一つ持つ表。
struct One(Texts);

impl Table for One {
    fn texts(&self, ComObject(this): ComObject) -> Option<&Texts> {
        (this == 1).then_some(&self.0)
    }
}

fn one() -> One {
    One(vec![("en-us".to_owned(), vec![65, 66]), ("ja-jp".to_owned(), vec![67])])
}

fn process() -> ProcessId {
    ProcessId::saved(1, NonZeroU32::MIN, InstanceId::new(1))
}

fn memory() -> BTreeMap<u32, u8> {
    (NAME..NAME + 0x1100).map(|at| (at, 0xAA)).collect()
}

fn strings<'a>(table: &'a One, memory: &'a mut BTreeMap<u32, u8>) -> Strings<'a> {
    Strings { table, guest: Guest::new(memory, process()) }
}

pub(crate) fn word(memory: &mut BTreeMap<u32, u8>, at: u32) -> u32 {
    u32::from_le_bytes(Guest::new(memory, process()).read(Va::new(at)).unwrap())
}

#[test]
fn a_part_is_copied_by_its_index() {
    let table = one();
    let mut memory = memory();
    assert_eq!(get_count(strings(&table, &mut memory), (ComObject(1),)), Ok(Answer::new(2)));
    assert!(get_count(strings(&table, &mut memory), (ComObject(2),)).is_err());
    assert_eq!(get_string_length(strings(&table, &mut memory), (ComObject(1), Index(0), Va::new(OUT))), Ok(Answer::new(0)));
    assert_eq!(word(&mut memory, OUT), 2);
    assert_eq!(get_locale_name_length(strings(&table, &mut memory), (ComObject(1), Index(2), Va::new(OUT))), Ok(Answer::new(0x8000_4005)));
    assert_eq!(word(&mut memory, OUT), u32::MAX);
    assert_eq!(get_string(strings(&table, &mut memory), (ComObject(1), Index(0), Va::new(OUT), DataLength(2))), Ok(Answer::new(0x8007_007A)));
    assert_eq!(word(&mut memory, OUT), 65);
    assert_eq!(get_locale_name(strings(&table, &mut memory), (ComObject(1), Index(1), Va::new(OUT), DataLength(0))), Ok(Answer::new(0x8007_007A)));
    assert_eq!(get_locale_name(strings(&table, &mut memory), (ComObject(1), Index(9), Va::new(OUT), DataLength(4))), Ok(Answer::new(0x8000_4005)));
    assert_eq!(word(&mut memory, OUT) & 0xFFFF, 0);
}

#[test]
fn a_locale_is_found_by_its_name() {
    let table = one();
    let mut memory = memory();
    Guest::new(&mut memory, process()).write(Va::new(NAME), &[b'J', 0, b'A', 0, b'-', 0, b'J', 0, b'P', 0, 0, 0]).unwrap();
    let args = (ComObject(1), Va::new(NAME), Va::new(OUT), Va::new(OUT + 4));
    assert_eq!(find_locale_name(strings(&table, &mut memory), args), Ok(Answer::new(0)));
    assert_eq!((word(&mut memory, OUT), word(&mut memory, OUT + 4)), (1, 1));
    assert_eq!(find_locale_name(strings(&table, &mut memory), (ComObject(1), Va::new(0), Va::new(OUT), Va::new(OUT + 4))), Ok(Answer::new(0x8007_0057)));
    assert_eq!((word(&mut memory, OUT), word(&mut memory, OUT + 4)), (u32::MAX, 0));
}

proptest! {
    #[test]
    fn a_locale_is_found_however_it_is_cased(wanted in "(en-us|ja-jp|fr-fr)", shout: bool) {
        let table = one();
        let mut memory = memory();
        let written = if shout { wanted.to_ascii_uppercase() } else { wanted.clone() };
        let bytes: Vec<u8> = written.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect();
        Guest::new(&mut memory, process()).write(Va::new(NAME), &bytes).unwrap();
        let answered = find_locale_name(strings(&table, &mut memory), (ComObject(1), Va::new(NAME), Va::new(OUT), Va::new(OUT + 4)));
        let position = ["en-us", "ja-jp"].iter().position(|locale| *locale == wanted);
        prop_assert_eq!(answered, Ok(Answer::new(0)));
        prop_assert_eq!(word(&mut memory, OUT), position.map_or(u32::MAX, |at| u32::try_from(at).unwrap()));
        prop_assert_eq!(word(&mut memory, OUT + 4), u32::from(position.is_some()));
    }

    #[test]
    fn a_name_is_copied_as_far_as_the_room(units in proptest::collection::vec(1_u16.., 0..20), room in 0_u32..30) {
        let mut memory = memory();
        let mut guest = Guest::new(&mut memory, process());
        let answered = name_written(&mut guest, units.clone(), (Va::new(OUT), Room(room))).unwrap();
        let room = usize::try_from(room).unwrap();
        if room == 0 {
            prop_assert_eq!(answered, Answer::new(SHORT_BUFFER));
        } else {
            let fitted = units.len().min(room.saturating_sub(1));
            prop_assert_eq!(answered, Answer::new(if units.len() < room { 0 } else { SHORT_BUFFER }));
            prop_assert_eq!(guest.wide_string(Va::new(OUT), 64), Ok(Some(units[..fitted].to_vec())));
        }
    }

    #[test]
    fn names_compare_without_ascii_case(name in "[a-zA-Z-]{0,8}", other in "[a-zA-Z-]{0,8}") {
        let units: Vec<u16> = other.encode_utf16().collect();
        prop_assert_eq!(alike(&name, &units), name.eq_ignore_ascii_case(&other));
    }

    #[test]
    fn a_count_is_the_same_number(length in 0_usize..100_000) {
        prop_assert_eq!(counted(length).map(usize::try_from), Ok(Ok(length)));
    }
}
