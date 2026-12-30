use proptest::prelude::*;
use sake_mem::guest::Va;

use super::{PolygonStipple, get_polygon_stipple};
use crate::order::Order;
use crate::order::perform::Makes;
use crate::view::testing::Host;

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]
    /// 置いた模様を読み出すと、置いた模様が戻る。
    #[test]
    fn a_pattern_comes_back(rows in proptest::collection::vec(any::<u8>(), 128)) {
        let mut host = Host::new();
        host.place(Va::new(0x100), &rows);
        let Some(Order::Stipple(pattern)) = PolygonStipple::make(host.view(), (Va::new(0x100),)).unwrap() else { panic!("模様の呼び出しでない") };
        host.context.groups.stipple = pattern;
        get_polygon_stipple(host.view(), (Va::new(0x200),)).unwrap();
        prop_assert_eq!(host.bytes(Va::new(0x200), 128), rows);
    }
}

#[test]
fn unreadable_patterns_fault() {
    let mut host = Host::new();
    assert!(PolygonStipple::make(host.view(), (Va::new(0x10),)).is_err());
    assert!(get_polygon_stipple(host.view(), (Va::new(0x10),)).is_err());
}
