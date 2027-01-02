//! 並びを作り、足し、消し、替える手順。

use proptest::prelude::*;
use sake_gdi32_core::strip::{Grain, Stamp};
use sake_gdi32_core::surface::Depth;
use sake_winapi::args::{Color, DataLength, Extent, Flags, Hbitmap, ImageList, Index};
use sake_winapi::step::Halt;

use super::{Add, AddMasked, Create, Making, NOT_ADDED, Remove, SPARE, SetBkColor, SetIconSize, make_room, shape_of, solid_width, stamp, strips, tint};
use crate::imagelist::List;
use crate::imagelist::ink::{Bitmap, Cmd, Script, Shape, Strips};
use crate::imagelist::world::{HANDLE, World, listed};

fn grain() -> impl Strategy<Value = Grain> {
    prop_oneof![Just(Grain::Screen), Just(Grain::Section(Depth::Rgb32)), Just(Grain::Section(Depth::Indexed4)), Just(Grain::Section(Depth::Rgb555))]
}

fn size() -> impl Strategy<Value = [u32; 2]> {
    [1..40_u32, 1..40_u32]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(300))]

    /// 作った並びは、尋ねた帯を持ち、画像が無い。
    #[test]
    fn creating_keeps_the_made_strips(width in 1..40_i32, height in 1..40_i32, flags in prop_oneof![0..0x100_u32, any::<u32>()], initial in 0..20_u32) {
        let mut world = World::default();
        let answer = world.drive::<Making<Create>>((Extent(width), Extent(height), Flags(flags), DataLength(initial), DataLength(initial)));
        if let Some((grain, masked)) = shape_of(flags) {
            prop_assert_eq!(answer.map(|answer| answer.value), Ok(HANDLE));
            let list = world.lists.get(&HANDLE).cloned();
            prop_assert!(list.is_some_and(|list| list.count == 0 && list.grain == grain && list.mask.is_some() == masked && list.image.0 >= 1000));
            prop_assert_eq!(world.ran.iter().map(Vec::len).sum::<usize>(), if masked { 2 } else { 1 });
        } else {
            prop_assert_eq!(answer.map(|answer| answer.value), Ok(0));
        }
    }

    /// 足すと、幅に入る数だけ増え、帯を作り直せば新しい帯を覚えて前の帯を消す。
    #[test]
    fn adding_counts_the_cut_pictures(size in size(), count in 0..10_u32, grain in grain(), mask: bool, pictures in 0..9_u32, masked: bool) {
        let mut world = World::default();
        let list = List { size, ..listed(count, grain, mask) };
        world.lists.insert(HANDLE, list.clone());
        world.shape = Shape { size: sake_geom::Size { width: size[0].saturating_mul(pictures), height: size[1] }, depth: Depth::Rgb32 };
        let other = Hbitmap(if masked { 9 } else { 0 });
        let answer = world.drive::<Making<Add>>((ImageList(HANDLE), Hbitmap(8), other)).map(|answer| answer.value);
        let after = world.lists.get(&HANDLE).map(|list| (list.count, list.image));
        if pictures == 0 {
            prop_assert_eq!(answer, Ok(NOT_ADDED));
            prop_assert_eq!(after, Some((count, list.image)));
        } else {
            prop_assert_eq!(answer, Ok(count));
            let grown = count.saturating_add(pictures) > list.capacity;
            prop_assert_eq!(after.map(|(count, _)| count), Some(count.saturating_add(pictures)));
            prop_assert_eq!(after.map(|(_, image)| image != list.image), Some(grown));
            let deleted = world.ran.iter().flatten().filter(|command| matches!(command, Cmd::Delete(_))).count();
            prop_assert_eq!(deleted, if grown { Strips::of(&list).bitmaps().len() } else { 0 });
        }
    }

    /// 透かす色で足すと、作ったマスクを最後に消す。深さが 24 と 32 ビットの他は断る。
    #[test]
    fn adding_with_a_key_drops_its_mask(size in size(), pictures in 0..5_u32, deep: bool) {
        let mut world = World::default();
        world.lists.insert(HANDLE, List { size, ..listed(0, Grain::Screen, true) });
        world.shape = Shape { size: sake_geom::Size { width: size[0].saturating_mul(pictures), height: size[1] }, depth: if deep { Depth::Rgb24 } else { Depth::Indexed8 } };
        let answer = world.drive::<Making<AddMasked>>((ImageList(HANDLE), Hbitmap(8), Color(0x00FF_00FF)));
        if deep {
            prop_assert!(answer.is_ok());
            prop_assert_eq!(world.ran.last().and_then(|commands| commands.last()), Some(&Cmd::Delete(Bitmap::Made(0))));
        } else {
            prop_assert!(matches!(answer, Err(Halt::Refused(_))));
        }
    }

    /// 消すと数が一つ (-1 なら全部) 減る。
    #[test]
    fn removing_lowers_the_count(size in size(), count in 0..10_u32, index in prop_oneof![0..12_u32, Just(u32::MAX)], mask: bool) {
        let mut world = World::default();
        world.lists.insert(HANDLE, List { size, ..listed(count, Grain::Screen, mask) });
        let answer = world.drive::<Making<Remove>>((ImageList(HANDLE), Index(index))).map(|answer| answer.value);
        let expected = if index == u32::MAX {
            0
        } else if index < count {
            count.saturating_sub(1)
        } else {
            count
        };
        prop_assert_eq!(answer, Ok(u32::from(index == u32::MAX || index < count)));
        prop_assert_eq!(world.lists.get(&HANDLE).map(|list| list.count), Some(expected));
    }

    /// 背景の色を置くと、前の色を答えて新しい色を覚える。
    #[test]
    fn recolouring_answers_the_previous_colour(size in size(), count in 0..6_u32, before in any::<u32>(), after in any::<u32>(), mask: bool) {
        let mut world = World::default();
        world.lists.insert(HANDLE, List { size, background: before, ..listed(count, Grain::Screen, mask) });
        let answer = world.drive::<Making<SetBkColor>>((ImageList(HANDLE), Color(after))).map(|answer| answer.value);
        prop_assert_eq!(answer, Ok(before));
        prop_assert_eq!(world.lists.get(&HANDLE).map(|list| list.background), Some(after));
    }

    /// 大きさを替えると画像が無くなり、描ける大きさなら帯を作り直す。
    #[test]
    fn resizing_empties_the_list(count in 0..6_u32, width in -4..40_i32, height in -4..40_i32) {
        let mut world = World::default();
        world.lists.insert(HANDLE, List { size: [50, 50], ..listed(count, Grain::Screen, true) });
        let answer = world.drive::<Making<SetIconSize>>((ImageList(HANDLE), Extent(width), Extent(height)));
        prop_assert_eq!(answer.map(|answer| (answer.value, answer.error.is_some())), Ok((1, width < 0 || height < 0)));
        let list = world.lists.get(&HANDLE).cloned();
        prop_assert!(list.is_some_and(|list| list.count == 0 && (list.image.0 >= 1000) == (width > 0 && height > 0)));
    }

    /// 帯の手順の部品: 大きさ 0 以下の並びは断り、足りる帯は作り直さず、マスクの無い帯は塗らない。
    #[test]
    fn script_parts(width in -3..9_i32, more in 0..9_u32) {
        let size = [width.cast_unsigned(), 4];
        let mut list = List { size, ..listed(1, Grain::Screen, false) };
        prop_assert_eq!(solid_width(&list).is_ok(), width > 0);
        let mut script = Script::default();
        tint(&mut script, &list, Strips::of(&list), 0, crate::pixels::under(0));
        prop_assert_eq!(script.made(), 0);
        let made = strips(&mut script, Grain::Mono, true, list.size, SPARE);
        script.made_by(Cmd::Color { size: sake_geom::Size { width: 1, height: 1 }, pixels: sake_gdi32_core::packed::Pixels { colors: Vec::new(), spare: None } });
        prop_assert_eq!(script.made(), 3);
        stamp(&mut script, made.image, made.image, sake_gdi32_core::strip::Place { to: sake_geom::Point { x: 0, y: 0 }, size: sake_geom::Size { width: 1, height: 1 }, from: sake_geom::Point { x: 0, y: 0 } }, Stamp::Copy);
        prop_assert_eq!(made.mask, Some(Bitmap::Made(1)));
        let fits = list.count.saturating_add(more) <= list.capacity;
        prop_assert_eq!(make_room(&mut script, &mut list, more).is_none(), fits);
    }
}
