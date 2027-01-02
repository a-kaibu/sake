use proptest::prelude::*;
use sake_gdi32_core::surface::Rgb;
use sake_geom::{Point, Size};

use super::{Art, BLACK, Bits, Method, Paint, Part, WHITE, folder_pixel, mono_pixel, part_of};
use crate::cursors::{Mono, Picture};

fn color() -> impl Strategy<Value = Rgb> {
    any::<(u8, u8, u8)>().prop_map(|(red, green, blue)| Rgb { red, green, blue })
}

proptest! {
    /// 受ける旗は 1・2・3 だけ。
    #[test]
    fn only_three_flags_are_measured(flags in prop_oneof![0_u32..5, any::<u32>()]) {
        let expected = match flags {
            1 => Some(Part::Mask),
            2 => Some(Part::Image),
            3 => Some(Part::Normal),
            _ => None,
        };
        prop_assert_eq!(part_of(flags), expected);
    }

    /// DI_NORMAL は (元の色 AND 面 1) XOR 面 2、他の旗は面をそのまま写し、元の色によらない。
    #[test]
    fn the_planes_mix_with_the_old_color(and in any::<bool>(), xor in any::<bool>(), old in color()) {
        let copied = |bit: bool| if bit { WHITE } else { BLACK };
        prop_assert_eq!(mono_pixel(Part::Mask, Bits { and, xor }, old), copied(and));
        prop_assert_eq!(mono_pixel(Part::Image, Bits { and, xor }, old), copied(xor));
        let mix = |old: u8| (if and { old } else { 0 }) ^ (if xor { 0xFF } else { 0 });
        prop_assert_eq!(mono_pixel(Part::Normal, Bits { and, xor }, old), Rgb { red: mix(old.red), green: mix(old.green), blue: mix(old.blue) });
    }

    /// フォルダーの絵は 32x32 の中にあり、周りに絵の無い画素を残す。
    #[test]
    fn the_folder_leaves_a_margin(x in prop_oneof![0_u32..34, any::<u32>()], y in prop_oneof![0_u32..34, any::<u32>()]) {
        let inside = |columns: core::ops::RangeInclusive<u32>, lines: core::ops::RangeInclusive<u32>| columns.contains(&x) && lines.contains(&y);
        let expected = inside(2..=13, 5..=8) || inside(2..=29, 8..=27);
        prop_assert_eq!(folder_pixel(Point { x, y }).is_some(), expected);
    }

    /// 白黒の絵は面の画素を描き、面の無い資源の絵は描けない。
    #[test]
    fn the_paint_draws_the_planes(and in any::<bool>(), xor in any::<bool>(), old in color(), stretch in any::<bool>()) {
        let plane = |bit: bool| vec![if bit { 0xFF_u8 } else { 0 }; 4 * 32];
        let mono = Mono { size: Size { width: 32, height: 32 }, planes: [plane(and), plane(xor)] };
        let method = if stretch { Method::Stretched { width: 32, height: 32 } } else { Method::Exact { part: Part::Normal } };
        let paint = Paint { dc: 1, x: 0, y: 0, size: Size { width: 32, height: 32 }, art: Art::Kept(Picture::Mono(mono)), method };
        prop_assert_eq!(paint.pixel(Point { x: 3, y: 4 }, old), Some(mono_pixel(Part::Normal, Bits { and, xor }, old)));
        let blind = Paint { art: Art::Kept(Picture::Extracted(None)), ..paint };
        prop_assert_eq!(blind.pixel(Point { x: 3, y: 4 }, old), None);
        let unread = Paint { art: Art::Loaded { module: 1, name: sake_pe::Key::Id(1) }, ..blind };
        prop_assert_eq!(unread.pixel(Point { x: 3, y: 4 }, old), None);
    }
}
