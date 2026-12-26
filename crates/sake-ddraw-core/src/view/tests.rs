use super::{LIGHT_WORDS, LIGHT2_WORDS, Window, fits, lamp, light_accepted, material_fill, material_words, walked};
use proptest::prelude::*;

fn bits(values: [f32; 6]) -> [u32; 6] {
    values.map(f32::to_bits)
}

#[test]
fn a_scaled_window_is_centred_as_measured() {
    let window = Window::scaled([1, 2, 8, 6], [4.0f32, 3.0].map(f32::to_bits));
    assert_eq!(window, Some(Window { area: [1, 2, 8, 6], clip: bits([-1.0, 1.0, 2.0, 2.0, 0.0, 1.0]) }));
    assert_eq!(window.map(|window| window.as_scaled()[4..].to_vec()), Some([4.0f32, 3.0, 1.0, 1.0].map(f32::to_bits).into_iter().chain([0, 0x3f80_0000]).collect()));
}

#[test]
fn a_boxed_window_reports_its_scale() {
    let window = Window::boxed([2, 1, 6, 8], bits([-1.5, 0.5, 3.0, 1.25, -0.5, 2.0]));
    let scaled = window.map(|window| window.as_scaled());
    assert_eq!(scaled, Some([2, 1, 6, 8, 0x4000_0000, 0x40cc_cccd, 0x3fc0_0000, 0x3f00_0000, 0, 0x3f80_0000]));
}

#[test]
fn empty_windows_are_refused() {
    let scale = [1.0f32, 1.0].map(f32::to_bits);
    assert_eq!(Window::scaled([0, 0, 0, 1], scale), None);
    assert_eq!(Window::scaled([0, 0, 1, 0], scale), None);
    assert_eq!(Window::scaled([0, 0, 1, 1], [0, scale[1]]), None);
    assert_eq!(Window::scaled([0, 0, 1, 1], [scale[0], 0]), None);
    for clip in [[-1.0, 1.0, 0.0, 2.0, 0.0, 1.0], [-1.0, 1.0, 2.0, 0.0, 0.0, 1.0], [-1.0, 1.0, 2.0, 2.0, 0.5, 0.5]] {
        assert_eq!(Window::boxed([0, 0, 1, 1], bits(clip)), None);
    }
    assert!(Window::boxed([0, 0, 0, 0], bits([-1.0, 1.0, -2.0, -2.0, 1.0, 0.0])).is_some());
}

#[test]
fn unknown_flags_and_strangers_are_not_walked() {
    assert_eq!(walked(&[1, 2], 1, 0), None);
    assert_eq!(walked(&[1, 2], 1, 3), None);
    assert_eq!(walked(&[1, 2], 3, 1), None);
    assert_eq!(walked(&[], 0, 2), Some(0));
    assert_eq!(walked(&[], 0, 4), Some(0));
}

#[test]
fn glspot_is_only_for_the_first_light() {
    let light = |len: usize, kind: u32| {
        let mut words = vec![0; len];
        words[1] = kind;
        light_accepted(&words)
    };
    assert!(light(LIGHT_WORDS, 5));
    assert!(!light(LIGHT2_WORDS, 5));
    assert!(!light(LIGHT_WORDS, 0));
    assert!(light(LIGHT2_WORDS, 1) && light(LIGHT2_WORDS, 4));
    assert!(!light(18, 1) && !light(21, 1));
}

#[test]
fn an_area_may_touch_the_edges_of_the_target() {
    assert!(fits([1, 2, 15, 14], 16, 16));
    assert!(!fits([2, 2, 15, 14], 16, 16));
    assert!(!fits([1, 3, 15, 14], 16, 16));
}

#[test]
fn the_whole_box_is_the_seventh_matrix() {
    let window = Window { area: [0, 0, 1, 1], clip: bits([-1.0, 1.0, 2.0, 2.0, 0.0, 1.0]) };
    #[rustfmt::skip]
    let seventh = [0.5, 0.0, 0.0, 0.0, 0.0, 0.5, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.5, 0.5, 0.0, 1.0];
    assert_eq!(window.unit(), seventh);
}

#[test]
fn background_channels_are_cut() {
    let mut words = [0; 20];
    for (slot, value) in words.iter_mut().skip(1).zip([0.5f32, 1.5, -1.0, 0.999]) {
        *slot = value.to_bits();
    }
    assert_eq!(material_fill(&words), 0xfe7f_ff00);
    words[17] = 7;
    assert_eq!(material_words(&words)[16], 7);
    assert_eq!(material_words(&words)[0], 0.5f32.to_bits());
}

#[test]
fn an_old_light_shines_and_an_inactive_one_is_gone() {
    let mut words: Vec<u32> = (0..19).collect();
    let out = lamp(&words).unwrap_or([0; 26]);
    assert_eq!(out[0], 1);
    assert_eq!(&out[1..5], &[2, 3, 4, 5]);
    assert_eq!(&out[5..9], &[2, 3, 4, 5]);
    assert_eq!(&out[9..13], &[0; 4]);
    assert_eq!(&out[13..16], &[6, 7, 8]);
    words.push(2);
    assert_eq!(lamp(&words), None);
    words[19] = 3;
    assert_eq!(lamp(&words).map(|out| [out[1], out[5]]), Some([2, 0]));
    assert_eq!(lamp(&[]), None);
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn next_walks_the_list_in_order(length in 0usize..6, at in 0usize..6) {
        let listed: Vec<u32> = (10..).take(length).collect();
        let from = listed.get(at).copied().unwrap_or(9);
        let expected = listed.get(at).map(|_| listed.get(at.saturating_add(1)).copied().unwrap_or(0));
        prop_assert_eq!(walked(&listed, from, 1), expected);
        prop_assert_eq!(walked(&listed, from, 2), Some(listed.first().copied().unwrap_or(0)));
        prop_assert_eq!(walked(&listed, from, 4), Some(listed.last().copied().unwrap_or(0)));
    }

    #[test]
    fn a_window_reads_back_what_it_was_given(area in any::<[u32; 4]>(), clip in any::<[u32; 6]>()) {
        if let Some(window) = Window::boxed(area, clip) {
            let words = window.as_boxed();
            prop_assert_eq!(&words[..4], &area[..]);
            prop_assert_eq!(&words[4..], &clip[..]);
        }
    }

    #[test]
    fn a_fitting_area_ends_inside_the_target(area in any::<[u32; 4]>(), width in 0u32..5000, height in 0u32..5000, small in [0u32..5001, 0u32..5001, 0u32..5001, 0u32..5001]) {
        for [x, y, wide, high] in [area, small] {
            let expected = u64::from(x).saturating_add(u64::from(wide)) <= u64::from(width) && u64::from(y).saturating_add(u64::from(high)) <= u64::from(height);
            prop_assert_eq!(fits([x, y, wide, high], width, height), expected);
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn a_fill_keeps_each_channel_within_one_step(channels in prop::array::uniform4(-1.0f32..2.0)) {
        let mut words = [0; 20];
        for (slot, channel) in words.iter_mut().skip(1).zip(channels) {
            *slot = channel.to_bits();
        }
        let [alpha, red, green, blue] = material_fill(&words).to_be_bytes();
        for (byte, channel) in [red, green, blue, alpha].into_iter().zip(channels) {
            let scaled = channel.clamp(0.0, 1.0) * 255.0;
            prop_assert!(f32::from(byte) <= scaled && scaled < f32::from(byte) + 1.0);
        }
    }

    #[test]
    fn a_lamp_shines_in_its_own_color_unless_told_not_to(kind in 1u32..5, color in prop::array::uniform4(1u32..), flags in 0u32..4) {
        let mut words = [0; LIGHT2_WORDS];
        words[1] = kind;
        words[2..6].copy_from_slice(&color);
        words[19] = flags;
        let out = lamp(&words);
        prop_assert_eq!(out.is_some(), flags & 1 != 0);
        if let Some(out) = out {
            prop_assert_eq!(out[0], kind);
            prop_assert_eq!(&out[1..5], &color);
            prop_assert_eq!(&out[5..9], if flags & 2 == 0 { &color } else { &[0; 4] });
        }
    }
}

#[test]
fn a_part_answers_only_its_own_interfaces() {
    let [first, second, third] = super::VIEWPORTS;
    for iid in [first, second, third, super::IID_IUNKNOWN] {
        assert!(super::Part::Viewport.answers(&iid));
        assert_eq!(super::Part::Light.answers(&iid), iid == super::IID_IUNKNOWN);
    }
    assert!(super::Part::Light.answers(&super::LIGHT));
    assert!(!super::Part::Viewport.answers(&super::LIGHT));
    assert!(!super::Part::Light.answers(&[0; 16]));
}

use crate::view::edges;

proptest::proptest! {
    #[test]
    fn the_edges_of_a_view(area in proptest::prelude::any::<[u32; 4]>()) {
        let [x, y, width, height] = area;
        let (left, top, right, bottom) = edges(area);
        proptest::prop_assert_eq!((left.cast_unsigned(), top.cast_unsigned()), (x, y));
        proptest::prop_assert_eq!((right.cast_unsigned(), bottom.cast_unsigned()), (x.saturating_add(width), y.saturating_add(height)));
    }
}
