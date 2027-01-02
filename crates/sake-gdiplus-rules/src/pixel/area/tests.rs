use proptest::prelude::*;

use super::*;

const ALL: [PixelFormat; 7] = [PixelFormat::Index8, PixelFormat::Rgb24, PixelFormat::Rgb32, PixelFormat::Argb32, PixelFormat::Pargb32, PixelFormat::Rgb565, PixelFormat::Argb64];

proptest! {
    #[test]
    fn a_side_rounds_half_up(quarters in prop::array::uniform4(-400_i32..400)) {
        let values = quarters.map(|quarter| Real::from_int(quarter) / Real::of(4.0));
        let [x, y, width, height] = quarters.map(|quarter| quarter.saturating_add(2).div_euclid(4));
        prop_assert_eq!(rounded(values), Some(Wanted { x, y, width, height }));
        prop_assert_eq!(rounded([values[0], values[1], values[2], Real::from_bits(0x7fc0_0000)]), None);
    }

    #[test]
    fn a_kept_area_is_inside(width in 0_u32..20, height in 0_u32..20, sides in prop::array::uniform4(-4_i32..24)) {
        let [x, y, across, down] = sides;
        let found = within(Size { width, height }, Wanted { x, y, width: across, height: down });
        let [left, top, wide, high] = sides.map(i64::from);
        let fits = left >= 0 && top >= 0 && wide > 0 && high > 0 && left.saturating_add(wide) <= i64::from(width) && top.saturating_add(high) <= i64::from(height);
        prop_assert_eq!(found.map(|found| found.map(u32::cast_signed)), fits.then_some(sides));
    }

    #[test]
    fn only_gray_stays_gray(from in 0_usize..7, to in 0_usize..7) {
        let all = [PixelFormat::Gray16, PixelFormat::Index8, PixelFormat::Rgb24, PixelFormat::Rgb32, PixelFormat::Argb32, PixelFormat::Pargb32, PixelFormat::Rgb565];
        let (from, to) = (all.get(from).copied().unwrap_or(PixelFormat::Gray16), all.get(to).copied().unwrap_or(PixelFormat::Gray16));
        prop_assert_eq!(from.converts_to(to), (from == PixelFormat::Gray16) == (to == PixelFormat::Gray16));
    }

    #[test]
    fn a_duplicate_follows_the_origin(from in 0_usize..7, to in 0_usize..7, flags: u32, loaded: bool, written: bool, whole: bool) {
        let (from, to) = (ALL.get(from).copied().unwrap_or(PixelFormat::Index8), ALL.get(to).copied().unwrap_or(PixelFormat::Index8));
        let source = Copied { from, to, flags, raw: RawFormat::Png, loaded, written, whole };
        let made = duplicate(source);
        prop_assert_eq!(made == Some(Duplicate::Shared), whole && from == to);
        if let Some(Duplicate::Turned { flags: kept, raw }) = made {
            let colors = [PixelFormat::Rgb24, PixelFormat::Rgb32, PixelFormat::Argb32, PixelFormat::Pargb32];
            prop_assert!(colors.contains(&to));
            prop_assert_eq!(raw == RawFormat::Png, loaded && !written && whole);
            let own = loaded && !written;
            prop_assert_eq!(kept, if own && !whole { to.image_flags() } else { flags });
        }
    }
}
