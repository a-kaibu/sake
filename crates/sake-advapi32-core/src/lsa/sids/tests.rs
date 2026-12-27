use proptest::prelude::*;
use sake_ordered::BTreeMap;

use super::*;
use crate::testing::process;

proptest! {
    #[test]
    fn a_sid_is_read_to_its_last_part(count in 0_u8..20, fill: u8) {
        let bytes: Vec<u8> = [1, count].into_iter().chain((0..usize::from(count).wrapping_mul(4).wrapping_add(6)).map(|_| fill)).collect();
        let mut memory: BTreeMap<u32, u8> = (0x1000_u32..).zip(bytes.iter().copied()).collect();
        let read = read_sid(&mut Guest::new(&mut memory, process()), Va::new(0x1000)).unwrap();
        prop_assert_eq!(read, (count <= 15).then_some(bytes));
    }
}
