//! HAL の装置の状態の性質。画素は guest/d3d7haltri の Windows の答えが見る。

use proptest::prelude::*;

use super::*;

fn defaults() -> Vec<u32> {
    (0..256).map(|index| state_default(Rasterizer::Hal, index).unwrap_or_default()).collect()
}

proptest! {
    #[test]
    fn unmeasured_states_are_not_drawn(index in 0..256usize, value: u32, stage in 0..3u32, word in 1..25u32) {
        let mut states = defaults();
        states[index] = value;
        let written = [(stage, word, value)];
        let scene = Scene { states: &states, stages: &written, viewport: [0, 0, 16, 16, 0, 1.0_f32.to_bits()], depth: Some(crate::depth::HalDepth::Sixteen), texture: None };
        let made = pipeline(&scene).is_some();
        prop_assert!(!made || scene.is_measured());
        let other = stage != 0 && value != texstate_default(crate::texels::Stage { stage, state: word });
        prop_assert!(!(made && other));
        let plain = Scene { stages: &[], states: &defaults(), ..scene };
        prop_assert!(pipeline(&plain).is_some());
    }

    #[test]
    fn whole_shapes_leave_nothing(code in 1..7u32, count in 0..100u32) {
        let Some(shape) = Shape::of(code) else { return Ok(()) };
        let made = (0..=count).any(|shapes| shapes >= 1 && shape.vertices(shapes) == count);
        let whole = is_whole(shape, count);
        prop_assert_eq!(whole, made);
    }

    #[test]
    fn only_the_measured_masks_have_a_format(flags: u32, bits in prop::sample::select(vec![16u32, 32]), masks: [u32; 4]) {
        let found = texture_format(PixelMasks { flags, four_cc: 0, bits, masks });
        let kinded = flags & 0x2_0040 != 0 && flags & 4 == 0 || flags == 2;
        let compressed = texture_format(PixelMasks { flags: 4, four_cc: u32::from_le_bytes(*b"DXT3"), bits: 0, masks }).is_some();
        prop_assert!(compressed);
        let packed = texture_format(PixelMasks { flags: 4, four_cc: u32::from_le_bytes(*b"YUY2"), bits: 0, masks }).is_none();
        prop_assert!(packed);
        prop_assert!(found.is_none() || kinded);
        let plain = texture_format(PixelMasks { flags: 0x41, four_cc: 0, bits: 32, masks: [0x00ff_0000, 0xff00, 0xff, 0xff00_0000] });
        prop_assert!(plain.is_some());
    }

    #[test]
    fn a_key_names_only_measured_pixels(low: u32, flags in prop::sample::select(vec![0x40u32, 0x41, 0x4, 0x20000]), bits in prop::sample::select(vec![8u32, 16, 32])) {
        let masks = if bits == 16 { [0xf800, 0x7e0, 0x1f, 0] } else { [0x00ff_0000, 0xff00, 0xff, 0xff00_0000] };
        let found = color_key(PixelMasks { flags, four_cc: 0, bits, masks }, low);
        let colored = flags & !1 == 0x40 && bits != 8;
        prop_assert_eq!(found.is_some(), colored && (flags != 0x41 || bits != 32 || low & 0xff00_0000 == 0) && (flags != 0x41 || bits != 16));
        prop_assert!(found.is_none_or(|key| key.value & !key.mask == 0));
    }

    #[test]
    fn only_the_measured_vertex_formats(fvf: u32) {
        let measured = is_measured_format(fvf);
        prop_assert!(!measured || fvf & 0x0e == 4 || fvf & 0x0e == 2);
        prop_assert!(is_measured_format(0x104) && is_measured_format(0x1c4));
    }
}
