use proptest::prelude::*;
use sake_mem::guest::Va;
use sake_winapi::args::{GlEnum, GlInt};

use super::{color_sub_table, color_table, get_color_table, get_color_table_parameter};
use crate::view::testing::Host;

const TEXTURE_2D: u32 = 0x0de1;
const RGBA: u32 = 0x1908;
const RGBA8: u32 = 0x8058;
const UNSIGNED_BYTE: u32 = 0x1401;
const WIDTH: u32 = 0x80d9;

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]
    /// 置いた色の表を読み出すと、置いた色が戻る。
    #[test]
    fn a_color_table_comes_back(colors in any::<[u8; 8]>(), patch in any::<[u8; 4]>()) {
        let mut host = Host::new();
        host.place(Va::new(0x100), &colors);
        host.place(Va::new(0x180), &patch);
        let (target, rgba, byte) = (GlEnum(TEXTURE_2D), GlEnum(RGBA), GlEnum(UNSIGNED_BYTE));
        color_table(host.view(), (target, GlEnum(RGBA8), GlInt(2), rgba, byte, Va::new(0x100))).unwrap();
        color_sub_table(host.view(), (target, GlInt(1), GlInt(1), rgba, byte, Va::new(0x180))).unwrap();
        get_color_table(host.view(), (target, rgba, byte, Va::new(0x200))).unwrap();
        prop_assert_eq!(host.bytes(Va::new(0x200), 4), colors.iter().copied().take(4).collect::<Vec<_>>());
        prop_assert_eq!(host.bytes(Va::new(0x204), 4), patch.to_vec());
        get_color_table_parameter::<i32>(host.view(), (target, GlEnum(WIDTH), Va::new(0x300))).unwrap();
        prop_assert_eq!(host.word(Va::new(0x300)), 2);
    }
}
