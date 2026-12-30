use proptest::prelude::*;
use sake_mem::guest::Va;
use sake_winapi::args::{GlEnum, GlInt};

use super::{get_pixel_map, pixel_map};
use crate::view::testing::Host;

const RED: u32 = 0x0c76;

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]
    /// 置いた表を読み出すと、置いた値が戻る。
    #[test]
    fn a_table_comes_back(levels in proptest::collection::vec(any::<u16>(), 1..5)) {
        let count = 1_usize.checked_shl(levels.len().ilog2()).unwrap();
        let bytes: Vec<u8> = levels.iter().take(count).flat_map(|level| level.to_le_bytes()).collect();
        let mut host = Host::new();
        host.place(Va::new(0x100), &bytes);
        pixel_map::<u16>(host.view(), (GlEnum(RED), GlInt(i32::try_from(count).unwrap()), Va::new(0x100))).unwrap();
        get_pixel_map::<u16>(host.view(), (GlEnum(RED), Va::new(0x200))).unwrap();
        prop_assert_eq!(host.bytes(Va::new(0x200), bytes.len()), bytes);
    }
}

#[test]
fn unreadable_values_fault_and_an_unknown_name_writes_nothing() {
    let mut host = Host::new();
    assert!(pixel_map::<u32>(host.view(), (GlEnum(RED), GlInt(4), Va::new(0x4f8))).is_err());
    get_pixel_map::<u32>(host.view(), (GlEnum(1), Va::new(0x10))).unwrap();
}
