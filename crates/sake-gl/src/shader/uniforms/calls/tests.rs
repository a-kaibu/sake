use proptest::prelude::*;
use sake_mem::guest::Va;
use sake_winapi::args::{GlEnum, GlInt};

use super::{uniform_floats, uniform_integer, uniform_integers, uniform_matrix, use_program};
use crate::view::testing::Host;

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]
    /// 場所 -1 は読まない番地でも止まらず、置く先のあるときの読めない番地は止まる。
    #[test]
    fn values_are_read_only_when_there_is_a_place(count in 1i32..4, name in any::<u32>(), value in any::<i32>(), transpose in any::<u32>()) {
        let mut host = Host::new();
        let (bad, count) = (Va::new(0x10), GlInt(count));
        use_program(host.view(), (GlEnum(name),)).unwrap();
        uniform_integer(host.view(), (GlInt(0), GlInt(value))).unwrap();
        prop_assert!(uniform_floats::<2>(host.view(), (GlInt(-1), count, bad)).is_ok());
        prop_assert!(uniform_integers::<1>(host.view(), (GlInt(-1), count, bad)).is_ok());
        prop_assert!(uniform_matrix::<2, 2>(host.view(), (GlInt(-1), count, GlEnum(transpose), bad)).is_ok());
        prop_assert!(uniform_floats::<2>(host.view(), (GlInt(0), count, bad)).is_err());
        prop_assert!(uniform_integers::<1>(host.view(), (GlInt(0), count, bad)).is_err());
        prop_assert!(uniform_matrix::<2, 2>(host.view(), (GlInt(0), count, GlEnum(transpose), bad)).is_err());
    }
}
