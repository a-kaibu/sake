use proptest::prelude::*;

use super::*;

const ALL: [Kind; 15] = [Kind::Index1, Kind::Index2, Kind::Index4, Kind::Index8, Kind::BlackWhite, Kind::Gray2, Kind::Gray4, Kind::Gray8, Kind::Gray16, Kind::Bgr24, Kind::Bgra32, Kind::Bgr48, Kind::Bgra64, Kind::Rgb48, Kind::Rgba64];

proptest! {
    #[test]
    fn every_kind_is_chosen_for_its_own_guid(at in 0..ALL.len()) {
        let kind = ALL.get(at).copied().ok_or_else(|| TestCaseError::fail("kind"))?;
        prop_assert_eq!(negotiated(kind.guid()), kind);
        let bits = kind.sample().bits();
        prop_assert!([1, 2, 4, 8, 16, 24, 32, 48, 64].contains(&bits));
        prop_assert_eq!(kind.indexed(), matches!(kind.sample(), Sample::Indexed1 | Sample::Indexed2 | Sample::Indexed4 | Sample::Indexed8));
    }

    #[test]
    fn colors_follow_the_kind(at in 0..ALL.len(), colors in prop::collection::vec(any::<u32>(), 0..8)) {
        let kind = ALL.get(at).copied().ok_or_else(|| TestCaseError::fail("kind"))?;
        let gray = matches!(kind.sample(), Sample::Gray1 | Sample::Gray2 | Sample::Gray4 | Sample::Gray8 | Sample::Gray16);
        let expected: Vec<[u8; 4]> = colors
            .iter()
            .filter(|_| !gray)
            .map(|&color| {
                let [alpha, red, green, blue] = color.to_be_bytes();
                [red, green, blue, if kind.indexed() { alpha } else { 0xff }]
            })
            .collect();
        prop_assert_eq!(kind.palette(&colors), expected);
    }

    #[test]
    fn rows_are_put_in_png_order(at in 0..ALL.len(), pixels in prop::collection::vec(any::<[u8; 8]>(), 0..5)) {
        let kind = ALL.get(at).copied().ok_or_else(|| TestCaseError::fail("kind"))?;
        // 画素のバイト数と、PNG の並びの何番目に WIC の何バイト目が来るか。
        let order: &[usize] = match kind {
            Kind::Bgr24 => &[2, 1, 0],
            Kind::Bgra32 => &[2, 1, 0, 3],
            Kind::Gray16 | Kind::Rgb48 | Kind::Rgba64 => &[1, 0],
            Kind::Bgr48 => &[5, 4, 3, 2, 1, 0],
            Kind::Bgra64 => &[5, 4, 3, 2, 1, 0, 7, 6],
            Kind::Index1 | Kind::Index2 | Kind::Index4 | Kind::Index8 | Kind::BlackWhite | Kind::Gray2 | Kind::Gray4 | Kind::Gray8 => &[0],
        };
        let mut row: Vec<u8> = pixels.concat();
        row.truncate(row.len().checked_div(order.len()).unwrap_or(0).saturating_mul(order.len()));
        let expected: Vec<u8> = row.chunks(order.len()).flat_map(|pixel| order.iter().filter_map(|&from| pixel.get(from).copied())).collect();
        kind.store(&mut row);
        prop_assert_eq!(row, expected);
    }
}
