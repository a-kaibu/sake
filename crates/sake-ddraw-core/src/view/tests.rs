use sake_raster::geom::{Rect, Size};
use super::{LIGHT_WORDS, LIGHT2_WORDS, Window, Walk, fits, lamp, light_accepted, material_fill, material_words, walked};
use super::{IID_IUNKNOWN, viewport_cleared, LIGHT, Part, VIEWPORTS, edges};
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
    assert_eq!(walked(&[1, 2], Walk { from: 1, flag: 0 }), None);
    assert_eq!(walked(&[1, 2], Walk { from: 1, flag: 3 }), None);
    assert_eq!(walked(&[1, 2], Walk { from: 3, flag: 1 }), None);
    assert_eq!(walked(&[], Walk { from: 0, flag: 2 }), Some(0));
    assert_eq!(walked(&[], Walk { from: 0, flag: 4 }), Some(0));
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
    assert!(fits([1, 2, 15, 14], Size { width: 16, height: 16 }));
    assert!(!fits([2, 2, 15, 14], Size { width: 16, height: 16 }));
    assert!(!fits([1, 3, 15, 14], Size { width: 16, height: 16 }));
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
        prop_assert_eq!(walked(&listed, Walk { from, flag: 1 }), expected);
        prop_assert_eq!(walked(&listed, Walk { from, flag: 2 }), Some(listed.first().copied().unwrap_or(0)));
        prop_assert_eq!(walked(&listed, Walk { from, flag: 4 }), Some(listed.last().copied().unwrap_or(0)));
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
            prop_assert_eq!(fits([x, y, wide, high], Size { width, height }), expected);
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

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 倍率で置いた視野は、同じ倍率を答える (単精度の割り算二回の丸めの中で)。真ん中が原点なので、端は幅の半分。
    #[test]
    fn a_scaled_window_reads_back_its_scale(area in [0u32..4096, 0u32..4096, 1u32..4096, 1u32..4096], scale in [0.01f32..1000.0, 0.01f32..1000.0]) {
        let window = Window::scaled(area, scale.map(f32::to_bits));
        prop_assert!(window.is_some());
        let Some(window) = window else { return Ok(()) };
        let words = window.as_scaled();
        prop_assert_eq!(&words[..4], &area);
        prop_assert_eq!(&words[8..], &[0, 1.0f32.to_bits()]);
        let read = [words[4], words[5]].map(f32::from_bits);
        for (read, asked) in read.iter().zip(&scale) {
            prop_assert!((read - asked).abs() <= asked * 1e-6);
        }
        let [_, _, wide, high, ..] = window.clip.map(f32::from_bits);
        prop_assert_eq!([words[6], words[7]].map(f32::from_bits), [wide / 2.0, high / 2.0]);
    }

    /// 光の記述は、二つの大きさのどちらかで、種類が 1 からその大きさの最後の種類まで。
    #[test]
    fn lights_are_judged_by_size_and_kind(length in 0usize..24, kind in prop_oneof![0u32..8, any::<u32>()], fill: u32) {
        let mut words = vec![fill; length];
        if let Some(slot) = words.get_mut(1) {
            *slot = kind;
        }
        let last = if length == LIGHT_WORDS { 5 } else if length == LIGHT2_WORDS { 4 } else { 0 };
        prop_assert_eq!(light_accepted(&words), kind != 0 && kind <= last);
    }

    /// 材質の色と鏡面は、大きさの語の次から 17 語をそのまま写す。
    #[test]
    fn a_material_is_copied_after_its_size(words in prop::collection::vec(any::<u32>(), 20)) {
        let Some(words) = words.first_chunk::<20>() else { return Ok(()) };
        let copied = material_words(words);
        prop_assert_eq!(copied.as_slice(), &words[1..18]);
    }

    /// 視野と光は、IUnknown と自分の番号だけに答え、互いの番号には答えない。
    #[test]
    fn parts_answer_only_their_own(iid: [u8; 16], at in 0usize..16, change in 1u8..=255) {
        prop_assert!([Part::Viewport, Part::Light].iter().all(|part| part.answers(&IID_IUNKNOWN)));
        prop_assert!(!Part::Viewport.answers(&LIGHT) && Part::Light.answers(&LIGHT));
        prop_assert!(VIEWPORTS.iter().all(|known| Part::Viewport.answers(known) && !Part::Light.answers(known)));
        prop_assert!(Part::ExecuteBuffer.answers(&super::EXECUTE_BUFFER) && !Part::Light.answers(&super::EXECUTE_BUFFER) && !Part::ExecuteBuffer.answers(&LIGHT));
        let mut near = LIGHT;
        near[at] ^= change;
        for iid in [iid, near] {
            prop_assert!(![Part::Viewport, Part::Light].iter().any(|part| part.answers(&iid)) || iid == IID_IUNKNOWN || iid == LIGHT || VIEWPORTS.contains(&iid));
        }
    }

    #[test]
    fn the_edges_of_a_view(area in any::<[u32; 4]>()) {
        let [x, y, width, height] = area;
        let Rect { left, top, right, bottom } = edges(area);
        prop_assert_eq!((left.cast_unsigned(), top.cast_unsigned()), (x, y));
        prop_assert_eq!((right.cast_unsigned(), bottom.cast_unsigned()), (x.saturating_add(width), y.saturating_add(height)));
    }
}

proptest! {
    #[test]
    fn depth_needs_a_depth_surface(flags: u32) {
        let (target, depth) = (flags % 2 == 1, flags / 2 % 2 == 1);
        prop_assert_eq!(viewport_cleared(flags, true), (target || depth).then_some(flags % 4));
        let without = if target { Some(1) } else { (flags == 2).then_some(0) };
        prop_assert_eq!(viewport_cleared(flags, false), without);
    }
}
