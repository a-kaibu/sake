use proptest::prelude::*;
use sake_winapi::args::{Bool32, ComObject, DataLength, SingleBits};
use sake_winapi::guest::Va;
use sake_winapi::step::Answer;

use super::*;
use crate::faces::calls::tests::{OUT, glyphs, memory, read};
use crate::newer::tests::{file, showing};

/// 番号の並びを置いた記憶。
fn asked_glyphs(list: &[u16]) -> sake_ordered::BTreeMap<u32, u8> {
    let mut memory = memory();
    for (at, byte) in (OUT + 0x80..).zip(list.iter().flat_map(|glyph| glyph.to_le_bytes())) {
        memory.insert(at, byte);
    }
    memory
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    /// 軸に沿う行列だけが横の倍率を持つ。
    #[test]
    fn only_axis_aligned_matrices_have_a_width_scale(m11 in -4.0_f32..4.0, m12 in -1_i8..2, m21 in -1_i8..2, m22 in -4.0_f32..4.0) {
        let expected = (m12 == 0 && m21 == 0).then_some(m11.abs());
        prop_assert_eq!(across([m11, f32::from(m12), f32::from(m21), m22]), expected);
    }

    /// 画素の数は、em の単位へ戻して丸める。
    #[test]
    fn pixels_come_back_in_design_units(pixels in 0_u16..200, upm in 1_u16..4096, ppem in 1_u16..200) {
        let found = design_units(Counted { pixels, upm }, ppem).unwrap();
        let exact = f64::from(pixels) * f64::from(upm) / f64::from(ppem);
        prop_assert!((f64::from(found) - exact).abs() <= 0.5);
    }

    /// 送り幅は、画素の整数の em の単位の数。
    #[test]
    fn compatible_advances_answer_in_design_units(size in 8_u16..40, glyph in 3_u16..300) {
        let (table, files) = (showing("verdana.ttf", 0), vec![file("verdana.ttf")]);
        let mut memory = asked_glyphs(&[glyph]);
        let em = SingleBits(f32::from(size).to_bits());
        let asked = (ComObject(3), em, SingleBits(1.0_f32.to_bits()), Va::new(0), Bool32(0), Bool32(0), DataLength(1), Va::new(OUT + 0x80), Va::new(OUT));
        prop_assert_eq!(get_gdi_compatible_glyph_advances(glyphs(&table, &files, &mut memory), asked), Ok(Answer::new(0)));
        let found = u32::from_le_bytes(read(&memory, OUT, 4).try_into().unwrap());
        let pixels = (f64::from(found) * f64::from(size) / 2048.0).round();
        prop_assert!((f64::from(found) - pixels * 2048.0 / f64::from(size)).abs() <= 0.5);
    }

    /// 寸法は、画素の大きさの整数倍に丸まる。大きさが正でなければ 0 を書く。
    #[test]
    fn compatible_metrics_snap_every_word(size in prop_oneof![Just(-1.0_f32), Just(0.0), Just(16.0)]) {
        let (table, files) = (showing("verdana.ttf", 0), vec![file("verdana.ttf")]);
        let mut memory = memory();
        let asked = (ComObject(3), SingleBits(size.to_bits()), SingleBits(1.0_f32.to_bits()), Va::new(0), Va::new(OUT));
        let valid = size > 0.0;
        prop_assert_eq!(get_gdi_compatible_metrics1(glyphs(&table, &files, &mut memory), asked), Ok(Answer::new(if valid { 0 } else { 0x8007_0057 })));
        let words: Vec<i16> = read(&memory, OUT, 44).as_chunks().0.iter().map(|pair| i16::from_le_bytes(*pair)).collect();
        for &word in words.iter().skip(1) {
            prop_assert_eq!(if valid { word % 128 } else { word }, 0);
        }
    }
}
