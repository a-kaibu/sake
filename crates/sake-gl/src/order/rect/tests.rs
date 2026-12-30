use proptest::prelude::*;
use sake_mem::guest::Va;

use super::RectangleBehind;
use crate::order::Order;
use crate::order::perform::Makes;
use crate::view::testing::Host;

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]
    /// 二つの角の値がそのまま呼び出しになる。
    #[test]
    fn corners_become_a_rectangle(values in any::<[i16; 4]>()) {
        let mut host = Host::new();
        let [a, b, c, d] = values.map(f32::from);
        host.place(Va::new(0x100), &values.map(i16::to_le_bytes).concat());
        let made = RectangleBehind::<i16>::make(host.view(), (Va::new(0x100), Va::new(0x104))).unwrap();
        prop_assert_eq!(made, Some(Order::Rectangle([[a, b], [c, d]])));
        prop_assert!(RectangleBehind::<i16>::make(host.view(), (Va::new(0x10), Va::new(0x104))).is_err());
    }
}
