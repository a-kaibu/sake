use crate::loaded::RawFormat;
use proptest::prelude::*;

use super::Resolution;
use super::{Refusal, load, png_signature};

#[test]
fn a_file_of_no_container_is_refused_as_windows() {
    assert_eq!(load(&[0; 64]), Err(Refusal::Invalid));
    assert_eq!(load(&[]), Err(Refusal::Invalid));
    assert!(!png_signature(&[0; 8]));
}

proptest! {
    #[test]
    fn any_bytes_after_a_signature_are_answered(head in prop::sample::select(vec![&b"BM"[..], b"GIF89a", b"\x89PNG\r\n\x1a\n", b"\xff\xd8"]), tail in prop::collection::vec(any::<u8>(), 0..96)) {
        let data = [head, &tail].concat();
        if let Ok(loaded) = load(&data) {
            prop_assert_eq!(loaded.rows.len(), usize::try_from(loaded.size.height).unwrap_or(usize::MAX));
        }
    }
}

/// 解像度が横 `across`、縦 `down` (1 m の画素の数) の 1x1 の 32 ビットの BMP。
fn bitmap(across: u32, down: u32) -> Vec<u8> {
    let mut data = vec![0; 58];
    let words = [(0, u32::from_le_bytes(*b"BM\0\0")), (2, 58), (10, 54), (14, 40), (18, 1), (22, 1), (26, 0x0020_0001), (38, across), (42, down)];
    for (at, word) in words {
        for (to, byte) in data.iter_mut().skip(at).zip(word.to_le_bytes()) {
            *to = byte;
        }
    }
    data
}

proptest! {
    #[test]
    fn only_a_screen_resolution_keeps_the_pixel_size(across in 3770_u32..3790, down in prop::sample::select(vec![0_u32, 2835, 3779, 3780])) {
        let loaded = load(&bitmap(across, down)).unwrap_or_else(|_| panic!("BMP は読める"));
        // 片方でも 0 なら解像度は無い (guest/gdipres.golden の bx0 と by0)。
        prop_assert_eq!(loaded.resolution.is_screen(), down == 0 || (3778..=3781).contains(&across) && (3778..=3781).contains(&down));
    }
}

#[test]
fn a_file_without_a_resolution_keeps_the_pixel_size() {
    assert!(load(&bitmap(0, 0)).is_ok_and(|loaded| loaded.resolution == Resolution::SCREEN));
}

proptest! {
    #[test]
    fn a_drawn_size_scales_with_the_resolution(side in 1_u32..2000, meter in 100_u32..20000) {
        let pixels = sake_geom::Size { width: side, height: side };
        let resolution = Resolution::of_meters([meter, meter]);
        let drawn = resolution.drawn_size(pixels);
        let dots = f64::from(meter) * 0.0254;
        let wanted = if resolution.is_screen() { f64::from(side) } else { f64::from(side) * 96.0 / dots };
        let close = drawn.is_some_and(|[width, _]| (f64::from(f32::from_bits(width.bits())) - wanted).abs() <= wanted * 1e-6);
        prop_assert!(close);
        let tiny = Resolution::of_dots([sake_vector::real::Real::of(0.5); 2]);
        prop_assert_eq!(tiny.drawn_size(pixels), None);
    }

    #[test]
    fn each_raw_format_has_its_own_guid(first in 0_usize..5, second in 0_usize..5) {
        let all = [RawFormat::Memory, RawFormat::Bmp, RawFormat::Jpeg, RawFormat::Png, RawFormat::Gif];
        let pair = all.get(first).zip(all.get(second));
        prop_assert!(pair.is_some_and(|(a, b)| (a.guid() == b.guid()) == (first == second)));
    }

    #[test]
    fn a_meter_count_is_a_resolution(meter in 1_u32..100_000) {
        let [across, down] = Resolution::of_meters([meter, meter]).dots();
        let dots = f64::from(meter) * 0.0254;
        prop_assert!((f64::from(f32::from_bits(across.bits())) - dots).abs() <= dots * 1e-6);
        prop_assert_eq!(across, down);
        prop_assert_eq!(Resolution::of_meters([meter, meter]).is_screen(), (3778..=3781).contains(&meter));
    }
}
