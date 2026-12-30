use proptest::prelude::*;
use sake_winapi::args::{Color, DataLength, Hdc, Hpalette, Number};
use sake_winapi::guest::Va;

use super::*;
use crate::palette::PC_RESERVED;
use crate::palette::model::{Bytes, DEFAULT_PALETTE, Model, SCREEN_DC, call, put};

const OUT: u32 = 0x8000;

proptest! {
    /// get_system_palette_entries は 256 の手前までを書き、常に 0 を返す。
    #[test]
    fn system_entries_stop_at_256(start in 0u32..300, count in 0u32..300) {
        let (mut table, mut memory) = (Model::default(), Bytes::default());
        put(&mut memory, OUT, &[0xAA; 1024]);
        let answer = call(&mut table, &mut memory, get_system_palette_entries, (Hdc(SCREEN_DC.0), Number(start), DataLength(count), Va::new(OUT)));
        prop_assert_eq!(answer, 0);
        let written = memory.values().filter(|byte| **byte != 0xAA).count();
        prop_assert_eq!(u32::try_from(written).expect("数"), count.min(256_u32.saturating_sub(start)).saturating_mul(4));
    }

    /// get_nearest_color は直の色を画面の DC でそのまま返し、get_nearest_palette_index は項目の番号か CLR_INVALID。
    #[test]
    fn nearest_answers(color in 0u32..0x0100_0000) {
        let (mut table, mut memory) = (Model::default(), Bytes::default());
        prop_assert_eq!(call(&mut table, &mut memory, get_nearest_color, (Hdc(SCREEN_DC.0), Color(color))), color);
        prop_assert!(call(&mut table, &mut memory, get_nearest_palette_index, (Hpalette(DEFAULT_PALETTE.0), Color(color))) < 20);
        prop_assert_eq!(call(&mut table, &mut memory, get_nearest_palette_index, (Hpalette(1), Color(color))), CLR_INVALID);
    }

    /// animate_palette は PC_RESERVED の項目だけを替え、resize_palette は作ったパレットだけを 1 から 1024 個にする。
    #[test]
    fn only_made_palettes_change(old in any::<u32>(), new in any::<u32>(), count in 0u32..2000) {
        let (mut table, mut memory) = (Model::default(), Bytes::default());
        let made = table.add(vec![old], crate::palette::PaletteOrigin::Listed).expect("ハンドル");
        put(&mut memory, OUT, &new.to_le_bytes());
        prop_assert_eq!(call(&mut table, &mut memory, animate_palette, (Hpalette(made.0), Number(0), DataLength(1), Va::new(OUT))), 1);
        prop_assert_eq!(table.entries(made), Some(&[if old & PC_RESERVED != 0 { new } else { old }][..]));
        let resized = call(&mut table, &mut memory, resize_palette, (Hpalette(made.0), DataLength(count)));
        prop_assert_eq!(resized == 1, (1..=1024).contains(&count));
        prop_assert_eq!(call(&mut table, &mut memory, resize_palette, (Hpalette(DEFAULT_PALETTE.0), DataLength(count))), 0);
    }
}
