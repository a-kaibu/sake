use proptest::prelude::*;

use super::*;
use crate::faces::calls::tests::{OUT, held, memory, read};
use crate::interop::calls::tests::interop;

proptest! {
    #![proptest_config(ProptestConfig::with_cases(100))]

    #[test]
    fn a_signature_is_read_from_the_file(at in any::<prop::sample::Index>(), object in prop_oneof![Just(0_u32), Just(3), Just(5)]) {
        let table = held(at);
        let mut memory = memory();
        let args = (ComObject(6), ComObject(object), Va::new(OUT));
        let face = signature::<OfFace>(interop(&table, &mut memory), args);
        match object {
            0 => {
                prop_assert_eq!(face, Ok(Answer::new(E_INVALIDARG)));
                prop_assert_eq!(read(&memory, OUT, 24), vec![0; 24]);
            }
            3 => prop_assert_eq!(face, Err(Halt::Refused(DwriteCase::AbsentFontFile.into()))),
            _ => prop_assert_eq!(face, Err(Halt::Refused(DwriteCase::NotObject.into()))),
        }
        let font = signature::<OfFont>(interop(&table, &mut memory), args);
        if object == 0 {
            prop_assert_eq!(font, Ok(Answer::new(E_INVALIDARG)));
        }
    }
}
