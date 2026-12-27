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
