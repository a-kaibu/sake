use proptest::prelude::*;
use sake_winapi::args::{Bool32, DataLength, Hdc, Hpalette, Number};
use sake_winapi::guest::{Guest, Va};

use super::*;
use crate::palette::model::{Bytes, MEMORY_DC, Model, SCREEN_DC, call, process, put};

const AT: u32 = 0x1000;
const OUT: u32 = 0x8000;

proptest! {
    /// create_palette で作った項目は get_palette_entries で同じに読め、set_palette_entries は範囲の項目だけを替える。
    #[test]
    fn entries_round_trip(entries in proptest::collection::vec(any::<u32>(), 1..40), new in any::<u32>(), start in 0u32..40) {
        let (mut table, mut memory) = (Model::default(), Bytes::default());
        let count = u32::try_from(entries.len()).expect("数");
        let word = u16::try_from(count).expect("数");
        let mut logical = vec![0, 3];
        logical.extend_from_slice(&word.to_le_bytes());
        logical.extend(entries.iter().flat_map(|entry| entry.to_le_bytes()));
        put(&mut memory, AT, &logical);
        let handle = Hpalette(call(&mut table, &mut memory, create_palette, (Va::new(AT),)));
        prop_assert_eq!(call(&mut table, &mut memory, get_palette_entries, (handle, Number(0), DataLength(0), Va::new(0))), count);
        prop_assert_eq!(table.entries(Hgdi(handle.0)), Some(entries.as_slice()));
        put(&mut memory, OUT, &new.to_le_bytes());
        let set = call(&mut table, &mut memory, set_palette_entries, (handle, Number(start), DataLength(1), Va::new(OUT)));
        prop_assert_eq!(set, u32::from(start < count));
        let wanted: Vec<u32> = entries.iter().zip(0..).map(|(old, index)| if index == start { new } else { *old }).collect();
        prop_assert_eq!(table.entries(Hgdi(handle.0)), Some(wanted.as_slice()));
    }

    /// select_palette は前のパレットを返し、realize_palette は画面の DC では 0、create_halftone_palette は画面の DC でだけ作る。
    #[test]
    fn selection_returns_the_old_palette(_seed in any::<u8>()) {
        let (mut table, mut memory) = (Model::default(), Bytes::default());
        let made = Hpalette(call(&mut table, &mut memory, create_halftone_palette, (Hdc(SCREEN_DC.0),)));
        let old = table.chosen;
        prop_assert_eq!(call(&mut table, &mut memory, select_palette, (Hdc(SCREEN_DC.0), made, Bool32(0))), old.0);
        prop_assert_eq!(table.chosen.0, made.0);
        prop_assert_eq!(call(&mut table, &mut memory, realize_palette, (Hdc(SCREEN_DC.0),)), 0);
        let refused = create_halftone_palette(Palettes { table: &mut table, guest: Guest::new(&mut memory, process()) }, (Hdc(MEMORY_DC.0),));
        prop_assert!(refused.is_err());
    }

    /// palette_object は項目の数を WORD で書き、小さい大きさでは何も書かない。
    #[test]
    fn palette_object_writes_the_count(count in 0usize..300, size in 0u32..8) {
        let mut memory = Bytes::default();
        put(&mut memory, OUT, &[0xAA; 2]);
        let answer = palette_object(Guest::new(&mut memory, process()), &vec![0; count], size, Va::new(OUT)).expect("答え");
        prop_assert_eq!(answer.value, if size < 2 { 0 } else { 2 });
        let written = u16::try_from(count).expect("数").to_le_bytes();
        prop_assert_eq!(memory.get(&OUT).copied(), Some(if size < 2 { 0xAA } else { written[0] }));
    }
}
