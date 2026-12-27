use proptest::prelude::*;
use sake_ordered::BTreeMap;

use super::*;
use crate::lsa::blocks::Field;
use crate::testing::process;

proptest! {
    #[test]
    fn only_an_open_handle_has_rights(asked: u32, other: u32) {
        let mut policies = Policies::default();
        let handle = policies.open(Access(asked)).unwrap();
        prop_assert_eq!(access(&policies, handle), Ok(Access(asked)));
        policies.close(handle);
        prop_assert_eq!(access(&policies, handle), Err(Some(CLOSED_CONTEXT)));
        prop_assert!(matches!(granted(&policies, handle), Ok(Err(CLOSED_CONTEXT))));
        prop_assert_eq!(access(&policies, 0), Err(Some(INVALID_HANDLE)));
        if other != 0 && other != handle {
            prop_assert_eq!(access(&policies, other), Err(None));
        }
    }

    #[test]
    fn every_block_is_written_and_handed_out(values in prop::collection::vec(any::<u32>(), 1..4), status: u32) {
        let mut memory: BTreeMap<u32, u8> = (0x1000..0x3000).map(|at| (at, 0)).collect();
        let outs: Vec<WordOut> = (0_u32..).zip(&values).map(|(index, _)| WordOut::narrow(Va::new(index.wrapping_mul(4).wrapping_add(0x1000)))).collect();
        let blocks = outs.iter().zip(&values).map(|(&out, &value)| Block { out, fields: vec![Field::Word(value)] }).collect();
        let Ok(Step::Ask(Allocate(sizes), pending)) = give(blocks, status, Some((Va::new(0x1100), 7))) else { panic!("no request") };
        prop_assert_eq!(sizes.len(), values.len());
        let taken: Vec<u32> = (0_u32..).zip(&sizes).map(|(index, _)| index.wrapping_mul(16).wrapping_add(0x2000)).collect();
        let done = finish(Guest::new(&mut memory, process()), pending, Some(taken.clone())).unwrap();
        prop_assert_eq!(done, Step::Done(Answer::new(status)));
        let mut guest = Guest::new(&mut memory, process());
        for ((out, at), value) in outs.iter().zip(taken).zip(values) {
            prop_assert_eq!(u32::from_le_bytes(guest.read(out.at()).unwrap()), at);
            prop_assert_eq!(u32::from_le_bytes(guest.read(Va::new(at)).unwrap()), value);
        }
        prop_assert_eq!(u32::from_le_bytes(guest.read(Va::new(0x1100)).unwrap()), 7);
    }
}
