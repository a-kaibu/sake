use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_winapi::args::Number;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::Answer;

use super::{PRODUCT_CORE, get_product_info};
use crate::testing::process;

const OUT: u32 = 0x1000;

proptest! {
    /// 種類を書く欄の四バイトだけが変わり、主版が 6 以上のときだけ TRUE。
    #[test]
    fn the_type_follows_the_major_version(major in prop_oneof![0u32..12, any::<u32>()], minor: u32) {
        let (_kernel, id) = process();
        let mut memory: BTreeMap<u32, u8> = (OUT..).take(8).map(|at| (at, 0xEE)).collect();
        let guest = Guest::new(&mut memory, id);
        let answer = get_product_info(guest, (Number(major), Number(minor), Number(0), Number(0), Va::new(OUT)));
        let known = major >= 6;
        prop_assert_eq!(answer, Ok(Answer::new(u32::from(known))));
        let kind: Vec<u8> = (OUT..).take(4).map(|at| *memory.get(&at).unwrap()).collect();
        prop_assert_eq!(kind, if known { PRODUCT_CORE } else { 0 }.to_le_bytes().to_vec());
        prop_assert_eq!(memory.get(&(OUT + 4)), Some(&0xEE));
    }
}
