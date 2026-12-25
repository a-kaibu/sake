//! COLORREF の読み方の性質。

use super::{BLACK, ColorRef, Kind, OutsideTable, entry};
use proptest::prelude::*;
use sake_raster::color::{Quad, Rgb};

/// 上の 8 ビットの印と端の番号が多く混ざる値。
fn word() -> impl Strategy<Value = u32> {
    let high = prop_oneof![Just(0u8), Just(1), Just(2), Just(0x10), Just(0x11), Just(0xFF), any::<u8>()];
    let third = prop_oneof![Just(0u8), Just(0xFF), any::<u8>()];
    (high, third, prop_oneof![0u16..6, any::<u16>()]).prop_map(|(high, third, index)| {
        let [low, middle] = index.to_le_bytes();
        u32::from_le_bytes([low, middle, third, high])
    })
}

/// 下の 3 バイトを赤・緑・青と読んだ色。
fn low_colour(word: u32) -> Rgb {
    let [red, green, blue, _] = word.to_le_bytes();
    Rgb { red, green, blue }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 描く色は、印の無い値はその色、パレットの番号はその項目 (無ければ黒)、色表の番号はその色。
    #[test]
    fn a_colour_is_read_by_its_marks(word in word(), entries in proptest::collection::vec(any::<u32>(), 0..5), table in proptest::collection::vec(any::<[u8; 4]>(), 0..5)) {
        let table: Vec<Quad> = table.iter().map(|&[blue, green, red, reserved]| Quad { blue, green, red, reserved }).collect();
        let index = usize::try_from(word % 0x1_0000).unwrap_or(0);
        let expected = if (word >> 24) % 2 == 1 {
            Ok(entries.get(index).map_or(BLACK, |&entry| low_colour(entry)))
        } else if (word >> 16) >= 0x10FF && (word & 0x10FF_0000) == 0x10FF_0000 {
            if table.is_empty() { Ok(BLACK) } else { table.get(index).map(|quad| quad.rgb()).ok_or(OutsideTable) }
        } else {
            Ok(low_colour(word))
        };
        prop_assert_eq!(ColorRef::new(word).color(&entries, &table), expected);
    }

    /// ゲストへ返す値は渡した値のままで、色から作った値はその色と読める。
    #[test]
    fn a_word_is_kept_and_a_colour_comes_back(word in word()) {
        prop_assert_eq!(ColorRef::new(word).word(), word);
        let color = low_colour(word);
        prop_assert_eq!(ColorRef::of(color).plain(), Some(color));
        prop_assert_eq!(ColorRef::of(color).kind(), Kind::Rgb(color));
    }
}

/// パレットの番号の外は黒。
#[test]
fn an_entry_past_the_end_is_black() {
    assert_eq!((entry(&[0x0033_2211], 0), entry(&[0x0033_2211], 1)), (Rgb { red: 0x11, green: 0x22, blue: 0x33 }, BLACK));
}
