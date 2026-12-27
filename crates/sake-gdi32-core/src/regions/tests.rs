//! 領域のバイト列の性質。

use super::{Array, data_len, element, header_rects, is_identity, rect_bytes, region_data};
use proptest::prelude::*;
use sake_raster::gdi::region::{Area, Mode, combine_scanline};

/// i32 に入る座標と、外れる座標。
fn coordinate() -> impl Strategy<Value = i64> {
    prop_oneof![-100i64..100, any::<i64>(), Just(-2_147_483_649), Just(2_147_483_648)]
}

/// 矩形。
fn area() -> impl Strategy<Value = Area> {
    (coordinate(), coordinate(), coordinate(), coordinate()).prop_map(|(left, top, right, bottom)| Area { left, top, right, bottom })
}

/// 4 バイトずつの値。
fn words(bytes: &[u8]) -> Vec<i32> {
    bytes.as_chunks::<4>().0.iter().map(|word| i32::from_le_bytes(*word)).collect()
}

/// i32 の両端に潰した座標。
fn clamped(area: Area) -> [i32; 4] {
    [area.left, area.top, area.right, area.bottom].map(|value| i32::try_from(value.clamp(i64::from(i32::MIN), i64::from(i32::MAX))).unwrap_or(0))
}

/// XFORM の 24 バイト。
fn xform(values: [f32; 6]) -> [u8; 24] {
    let mut bytes = [0; 24];
    for (slot, value) in bytes.as_chunks_mut::<4>().0.iter_mut().zip(values) {
        *slot = value.to_le_bytes();
    }
    bytes
}

/// 単位行列の値が多く混ざる値。
fn entry() -> impl Strategy<Value = f32> {
    prop_oneof![Just(0.0f32), Just(-0.0), Just(1.0), Just(f32::NAN), any::<f32>()]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn the_size_counts_the_header_and_the_rectangles(rects in prop_oneof![0u32..100, any::<u32>()]) {
        prop_assert_eq!(u64::from(data_len(rects)), u64::from(rects).saturating_mul(16).saturating_add(32).min(u64::from(u32::MAX)));
    }

    #[test]
    fn a_rectangle_reads_back(area in area()) {
        prop_assert_eq!(words(&rect_bytes(area)), clamped(area).to_vec());
    }

    #[test]
    fn the_data_holds_the_header_and_every_rectangle(areas in prop::collection::vec(area(), 0..8), bound in area()) {
        let bytes = region_data(&areas, bound);
        let count = i32::try_from(areas.len()).unwrap_or(0);
        let mut expected = vec![32, 1, count, count.saturating_mul(16)];
        expected.extend(clamped(bound));
        for area in &areas {
            expected.extend(clamped(*area));
        }
        prop_assert_eq!(words(&bytes), expected);
        prop_assert_eq!(Ok(data_len(u32::try_from(areas.len()).unwrap_or(0))), u32::try_from(bytes.len()));
    }

    #[test]
    fn the_count_is_the_third_word(words in any::<[u32; 8]>()) {
        let mut header = [0; 32];
        for (slot, word) in header.as_chunks_mut::<4>().0.iter_mut().zip(words) {
            *slot = word.to_le_bytes();
        }
        let [_, _, count, bytes, ..] = words;
        prop_assert_eq!(header_rects(&header), count);
        prop_assert_eq!(super::header_bytes(&header), bytes);
    }

    #[test]
    fn only_the_identity_passes(values in [entry(), entry(), entry(), entry(), entry(), entry()]) {
        let [a, b, c, d, e, f] = values;
        let identity = a == 1.0 && d == 1.0 && [b, c, e, f].iter().all(|&zero| zero == 0.0);
        prop_assert_eq!(is_identity(&xform(values)), identity);
        prop_assert!(is_identity(&xform([1.0, -0.0, 0.0, 1.0, 0.0, -0.0])));
    }

    #[test]
    fn an_element_address_wraps(base in any::<u32>(), index in any::<u32>(), stride in 0u32..32) {
        let sum = u64::from(base).wrapping_add(u64::from(index).wrapping_mul(u64::from(stride))) & u64::from(u32::MAX);
        prop_assert_eq!(u64::from(element(Array { base, stride }, index)), sum);
    }
}

proptest! {
    /// complexity は矩形の数で 1・2・3。対角の二点の順は結果を変えない。知らない塗り方は無い。
    #[test]
    fn either_diagonal_makes_the_same_box([x, y, u, v] in any::<[i32; 4]>(), mode in any::<u32>()) {
        let made = super::ordered_box([x, y, u, v]);
        prop_assert_eq!(super::ordered_box([u, v, x, y]), made);
        prop_assert!(made.left <= made.right && made.top <= made.bottom);
        prop_assert_eq!(super::is_winding(mode), match mode { 1 => Some(false), 2 => Some(true), _ => None });
    }

    /// 複雑さは矩形の数で決まる。
    #[test]
    fn the_complexity_counts_the_rectangles(count in 0i64..5) {
        let areas: Vec<Area> = (0..count).map(|at| Area { left: at.saturating_mul(10), top: at.saturating_mul(10), right: at.saturating_mul(10).saturating_add(5), bottom: at.saturating_mul(10).saturating_add(5) }).collect();
        let region = combine_scanline(&areas, &[], Mode::Or);
        let expected = match count { 0 => 1, 1 => 2, _ => 3 };
        prop_assert_eq!(super::complexity(&region), expected);
    }
}
