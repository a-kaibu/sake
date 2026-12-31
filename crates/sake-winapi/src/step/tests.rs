use proptest::prelude::*;

use super::*;
use crate::guest::{Access, Cause, MemFault};

proptest! {
    #[test]
    fn a_long_answer_keeps_its_64_bits(value: u64, narrow: u32) {
        let answer = Answer::wide(None, value);
        prop_assert_eq!(answer.long(), Some(value));
        prop_assert_eq!(u64::from(answer.value), value & u64::from(u32::MAX));
        prop_assert_eq!(Answer::new(narrow).long(), None);
    }

    #[test]
    fn a_message_answer_keeps_its_value(value: u64, low: u32) {
        let long = MessageAnswer(value);
        prop_assert_eq!(MessageAnswer::from_halves(long.halves()), long);
        let fits = u64::from_le_bytes(i64::from(low.cast_signed()).to_le_bytes());
        prop_assert_eq!(MessageAnswer::short(low), MessageAnswer(fits));
        prop_assert_eq!(MessageAnswer::short(low).answer(), Answer::new(low));
        // 上の語が下の語の符号でなければ、64 ビットの値のまま返す。
        let other = fits ^ (1 << 40);
        prop_assert_eq!(MessageAnswer(other).answer().long(), Some(other));
    }
}

proptest! {
    #[test]
    fn only_a_fault_becomes_the_refusal(addr: u32, value: u32) {
        let fault: Result<u32, Halt> = Err(Halt::Fault(MemFault { addr, access: Access::Read, cause: Cause::NotPresent }));
        let case = Case::new("T", "A", "a");
        let other: Result<u32, Halt> = Err(Halt::Refused(Case::new("T", "B", "b")));
        prop_assert_eq!(refuse_fault(fault, case), Err(Halt::Refused(case)));
        prop_assert_eq!(refuse_fault(Ok(value), case), Ok(value));
        prop_assert_eq!(refuse_fault(other, case), other);
    }
}
