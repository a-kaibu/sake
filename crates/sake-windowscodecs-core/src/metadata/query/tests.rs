use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_winapi::guest::Guest;

use super::*;
use crate::testing::word;

const OUT: u32 = 0x100;

fn lent<'a>(objects: &'a mut Objects, memory: &'a mut BTreeMap<u32, u8>) -> State<'a> {
    State { objects, ansi: |_| None, guest: Guest::sole(memory), word: sake_winapi::word::Word::Narrow }
}

fn cleared() -> BTreeMap<u32, u8> {
    (OUT..OUT + 16).map(|at| (at, 0xcc)).collect()
}

proptest! {
    #[test]
    fn a_counted_value_keeps_its_address_past_the_padding(first in any::<u32>(), second in any::<u32>()) {
        let narrow = laid(65, Words { first, second });
        let wide = shaped(narrow, true, Word::Wide);
        prop_assert_eq!(wide.len(), 24);
        prop_assert_eq!(&wide[..12], &narrow[..12]);
        prop_assert_eq!(&wide[16..20], &second.to_le_bytes()[..]);
        prop_assert_eq!(shaped(narrow, true, Word::Narrow), narrow.to_vec());
        prop_assert_eq!(&shaped(narrow, false, Word::Wide)[..16], &narrow[..]);
    }

    #[test]
    fn a_value_is_written_after_the_reading_is_shown(number in any::<u32>(), bytes in prop::collection::vec(any::<u8>(), 0..8), address in any::<u32>()) {
        let (mut objects, mut memory) = (Objects::default(), cleared());
        let done = varied(lent(&mut objects, &mut memory), Va::new(OUT), Value::Long(number));
        let ok = matches!(done, Ok(Step::Done(Answer { value: 0, .. })));
        prop_assert!(ok);
        prop_assert_eq!(word(&memory, OUT), 19);
        prop_assert_eq!(word(&memory, OUT + 8), number);
        let Ok(Step::Ask(Wanted::Place(placed), next)) = varied(lent(&mut objects, &mut memory), Va::new(OUT), Value::Bytes(bytes.clone())) else { panic!("置く頼みが無い") };
        prop_assert_eq!(placed.as_slice(), bytes.as_slice());
        let done = GetMetadataByName::resume(lent(&mut objects, &mut memory), next, Supplied::Placed(address));
        let ok = matches!(done, Ok(Step::Done(Answer { value: 0, .. })));
        prop_assert!(ok);
        prop_assert_eq!(word(&memory, OUT), 0x1011);
        prop_assert_eq!(word(&memory, OUT + 8), u32::try_from(bytes.len()).unwrap());
        prop_assert_eq!(word(&memory, OUT + 12), address);
        let unmeasured = missing(None);
        let halted = matches!(unmeasured, Err(Halt::Refused(_)));
        prop_assert!(halted);
        let known = matches!(missing(Some(number)), Ok(Step::Done(Answer { value, .. })) if value == number);
        prop_assert!(known);
    }
}
