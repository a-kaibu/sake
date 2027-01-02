//! 画像を描く手順。

use proptest::prelude::*;
use sake_gdi32_core::strip::Grain;
use sake_gdi32_core::surface::Depth;
use sake_winapi::step::{Halt, Step};
use sake_winapi::word::Word;

use super::indirect::{Asked, Sizes, request, sizes, transfer_of, unmeasured};
use super::{Draw, DrawEx, Job, Spot, advance, begin, silhouette};
use crate::imagelist::List;
use crate::imagelist::ink::Survey;
use crate::imagelist::world::{HANDLE, World, listed};
use crate::pixels::CLR_NONE;
use sake_winapi::args::{Color, Coord, Extent, Flags, Hdc, ImageList, Index};

fn grain() -> impl Strategy<Value = Grain> {
    prop_oneof![
        Just(Grain::Screen),
        Just(Grain::Section(Depth::Rgb32)),
        Just(Grain::Section(Depth::Rgb24)),
        Just(Grain::Section(Depth::Indexed4)),
        Just(Grain::Section(Depth::Indexed8)),
        Just(Grain::Section(Depth::Rgb555)),
    ]
}

fn colour() -> impl Strategy<Value = u32> {
    prop_oneof![Just(CLR_NONE), Just(0xFF00_0000), 0..0x0100_0000_u32]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(2000))]

    /// どんな並びと印と色でも、描くと TRUE で、描くために作ったビットマップは全て消す。
    #[test]
    fn drawing_leaves_no_bitmap(
        grain in grain(), mask: bool, count in 1..6_u32, index in 0..8_u32, style in 0..0x40_u32, back in colour(), fore in colour(),
        size in (0..40_u32, 0..40_u32), holds: bool, strip in [16..80_u32, 16..80_u32].prop_map(sake_geom::Size::from), dc in 0..3_u32,
    ) {
        let mut world = World::default();
        world.survey = Survey { image: strip, mask: strip, holds, highlight: 0x00C0_0000 };
        world.lists.insert(HANDLE, listed(count, grain, mask));
        let args = (ImageList(HANDLE), Index(index), Hdc(dc), Coord(1), Coord(2), Extent(size.0.cast_signed()), Extent(size.1.cast_signed()), Color(back), Color(fore), Flags(style));
        let answer = world.drive::<DrawEx>(args);
        prop_assert_eq!(answer.map(|answer| (answer.value, answer.error.is_some())), Ok((u32::from(index < count), index < count && dc == 0)));
        prop_assert_eq!(world.ran.is_empty(), index >= count || dc == 0);
        for commands in &world.ran {
            prop_assert!(World::kept(commands).is_empty());
        }
    }

    /// ImageList_Draw は画像の大きさで描く。大きさが 0 以下の並びは断る。
    #[test]
    fn plain_drawing(side in -2..20_i32) {
        let mut world = World::default();
        world.lists.insert(HANDLE, List { size: [side.cast_unsigned(), 16], ..listed(1, Grain::Screen, false) });
        let answer = world.drive::<Draw>((ImageList(HANDLE), Index(0), Hdc(3), Coord(0), Coord(0), Flags(0)));
        if side > 0 {
            prop_assert_eq!(answer.map(|answer| answer.value), Ok(1));
        } else {
            prop_assert!(matches!(answer, Err(Halt::Refused(_))));
        }
    }

    /// IMAGELISTDRAWPARAMS の欄は、x86 では詰めて、x64 では番地の幅の欄を 8 バイトにして並ぶ。
    #[test]
    fn the_parameters_are_read_at_either_width(wide: bool, list: u32, index: u32, dc: u32, rest: [u32; 10]) {
        let width = if wide { Word::Wide } else { Word::Narrow };
        let mut words = vec![0];
        if wide {
            words.extend([0, list, 0, index, 0, dc, 0]);
        } else {
            words.extend([list, index, dc]);
        }
        words.extend(rest);
        let [x, y, cx, cy, left, top, back, fore, style, rop] = rest;
        let asked = request(width, &words);
        prop_assert_eq!(asked.map(|asked| (asked.list, asked.cx)), Some((ImageList(list), cx.cast_signed())));
        let job = asked.map(|Asked { job, .. }| job);
        prop_assert_eq!(job.map(|job| (job.index, job.dc, job.back, job.fore, job.style, job.rop)), Some((index, dc, back, fore, style, rop)));
        let shift = cx.cast_signed().min(0);
        prop_assert_eq!(job.map(|job| job.size), Some(sake_geom::Size { width: cx.cast_signed().unsigned_abs(), height: cy }));
        prop_assert_eq!(job.map(|job| (job.at, job.from)), Some((sake_geom::Point { x: x.cast_signed().saturating_add(shift), y: y.cast_signed() }, sake_geom::Point { x: left.cast_signed().saturating_add(shift), y: top.cast_signed() })));
        let bytes = u32::try_from(words.len()).map(|count| count.saturating_mul(4));
        prop_assert_eq!(bytes, Ok(sizes(width).short));
        prop_assert_eq!(request(width, &words[..words.len().saturating_sub(1)]), None);
        let Sizes { short, full } = sizes(width);
        prop_assert!(short < full);
    }

    /// ILD_ROP の無い指定は、幅も高さも負でなければ断らない。切り出す重ねも同じ。
    #[test]
    fn cuts_without_a_rop_are_measured(side in (1..64_u32, 1..64_u32), size in (1..64_u32, 1..64_u32), from in (-8..8_i32, -8..8_i32), style in 0..0x40_u32) {
        let list = List { size: side.into(), ..listed(1, Grain::Screen, true) };
        let job = Job { size: sake_geom::Size { width: size.0, height: size.1 }, from: sake_geom::Point { x: from.0, y: from.1 }, style: style & !0x40, ..Job::clear(0, Spot { dc: 1, at: sake_geom::Point { x: 0, y: 0 } }) };
        prop_assert!(!unmeasured(&job, 1, &list));
        let negative = Job { size: sake_geom::Size { width: size.0, height: u32::MAX }, ..job };
        prop_assert!(unmeasured(&negative, 1, &list));
    }

    /// 知らない dwRop は、帯やマスクをそのまま出すときだけ断る。
    #[test]
    fn unknown_rops_are_refused_only_where_they_apply(rop: u32, image: bool) {
        prop_assume!(transfer_of(rop).is_none());
        let list = listed(1, Grain::Screen, true);
        let style = if image { 0x60 } else { 0x40 };
        let job = Job { style, rop, ..Job::clear(0, Spot { dc: 1, at: sake_geom::Point { x: 0, y: 0 } }) };
        prop_assert_eq!(unmeasured(&job, 0, &list), image);
    }

    /// 他の部品が描く頼みも、尋ねてから一度の手順で描く。
    #[test]
    fn clear_drawing(index in 0..3_u32) {
        let mut world = World::default();
        world.lists.insert(HANDLE, List { background: 0x0012_3456, ..listed(2, Grain::Section(Depth::Rgb32), true) });
        let step = begin(&world.view(), "ImageList_Draw", ImageList(HANDLE), Job::clear(index, Spot { dc: 3, at: sake_geom::Point { x: 0, y: 0 } }));
        if index < 2 {
            prop_assert!(matches!(step, Ok(Step::Ask(..))));
            if let Ok(Step::Ask(_, next)) = step {
                let told = crate::imagelist::ink::Told::Surveyed(world.survey);
                prop_assert!(matches!(advance(world.view(), "ImageList_Draw", next, told), Ok(Step::Ask(..))));
            }
        } else {
            prop_assert!(matches!(step, Ok(Step::Done(_))));
        }
    }

    /// 形は、マスクが黒く色が白でない画素。
    #[test]
    fn silhouettes(pixels in proptest::collection::vec((proptest::option::of(any::<u32>()), proptest::option::of(any::<u32>())), 0..20)) {
        let colors: Vec<Option<u32>> = pixels.iter().map(|pixel| pixel.0).collect();
        let masks: Vec<Option<u32>> = pixels.iter().map(|pixel| pixel.1).collect();
        let shaped = silhouette(&colors, Some(&masks));
        let expected: Vec<bool> = pixels.iter().map(|&(color, mask)| mask.is_some_and(|mask| mask.trailing_zeros() >= 24) && color.is_some_and(|color| color & 0x00FF_FFFF != 0x00FF_FFFF)).collect();
        prop_assert_eq!(silhouette(&colors, None).len(), colors.len());
        prop_assert_eq!(shaped, expected);
    }
}
