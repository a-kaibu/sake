use super::{LIGHT_WORDS, LIGHT2_WORDS, Window, fits, light_accepted, walked};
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
