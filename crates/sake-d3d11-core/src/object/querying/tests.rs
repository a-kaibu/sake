//! 問い合わせを作る方法の性質の試験。

use proptest::prelude::*;
use sake_winapi::args::ComObject;
use sake_winapi::guest::Guest;

use super::super::testing::{OUT, THIS, a_device, memory, table};
use super::*;

/// 説明の語の番地 (出力先の後ろの、書ける所)。
const DESC: u32 = 0x4000;

proptest! {
    #[test]
    fn a_query_is_made_only_for_known_kinds(kind in any::<u32>(), misc in 0u32..3) {
        let objects = table(a_device());
        let mut memory = memory(0);
        for (at, byte) in (DESC..).zip([kind, misc, 0].iter().flat_map(|word| word.to_le_bytes())) {
            memory.insert(at, byte);
        }
        let creating = Creating { objects: &objects, guest: Guest::sole(&mut memory) };
        let args = (ComObject(THIS), Va::new(DESC), Va::new(OUT));
        let done = CreateQuery::start(creating, args);
        match (size(kind), misc) {
            (Some(_), 0) => {
                let made = matches!(done, Ok(Step::Ask(Making { which: Which::New { .. }, face: Face::Main, then: None }, _)));
                prop_assert!(made);
            }
            (Some(_), _) => {
                let stopped = matches!(done, Err(Halt::Refused(_)));
                prop_assert!(stopped);
            }
            (None, _) => {
                let declined = matches!(done, Ok(Step::Done(_)));
                prop_assert!(declined);
            }
        }
    }
}

proptest! {
    #[test]
    fn a_counter_is_never_made(counter in any::<u32>()) {
        let objects = table(a_device());
        let mut memory = memory(0);
        for (at, byte) in (DESC..).zip([counter, 0].iter().flat_map(|word| word.to_le_bytes())) {
            memory.insert(at, byte);
        }
        let view = Described { objects: &objects, guest: Guest::sole(&mut memory) };
        let answer = create_counter10(view, (ComObject(THIS), Va::new(DESC), Va::new(OUT)));
        let expected = if known_counter10(counter) { UNSUPPORTED } else { E_INVALIDARG };
        prop_assert_eq!(answer, Ok(Answer::new(expected)));
    }
}
