//! アイコンを足し、置き換える手順。

use proptest::prelude::*;
use sake_gdi32_core::packed::Pixels;
use sake_gdi32_core::strip::Grain;
use sake_gdi32_core::surface::{Depth, Rgb};
use sake_winapi::args::{Hicon, ImageList, Index};
use sake_winapi::step::Halt;

use super::{Cover, Dab, ReplaceIcon, painted};
use crate::imagelist::List;
use crate::imagelist::ink::{Colors, Glyph};
use crate::imagelist::making::NOT_ADDED;
use crate::imagelist::world::{HANDLE, World, listed};
use crate::pixels::CLR_NONE;

fn glyph(side: u32, top: u8) -> Glyph {
    let pixels = usize::try_from(side.saturating_mul(side)).unwrap_or(0);
    let color = Rgb { red: 1, green: 2, blue: 3 };
    Glyph { size: sake_geom::Size { width: side, height: side }, mask: vec![Rgb { red: 0, green: 0, blue: 0 }; pixels], colors: Colors::Drawn(Pixels { colors: vec![color; pixels], spare: Some(vec![top; pixels]) }) }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(200))]

    /// 終わりに足すと数が増え、置き換えると増えない。作ったビットマップは帯のほかは全て消す。
    #[test]
    fn places_the_icon(count in 0..6_u32, index in prop_oneof![0..8_u32, Just(u32::MAX)], side in 1..20_u32, mask: bool, back in prop_oneof![Just(CLR_NONE), 0..0x0100_0000_u32]) {
        let mut world = World::default();
        world.lists.insert(HANDLE, List { background: back, ..listed(count, Grain::Section(Depth::Rgb32), mask) });
        world.glyph = Some(glyph(side, 0));
        let answer = world.drive::<ReplaceIcon>((ImageList(HANDLE), Index(index), Hicon(5)));
        let at = if index == u32::MAX { Some(count) } else { (index < count).then_some(index) };
        prop_assert_eq!(answer.map(|answer| answer.value), Ok(at.unwrap_or(NOT_ADDED)));
        let grown = u32::from(at == Some(count));
        prop_assert_eq!(world.lists.get(&HANDLE).map(|list| list.count), Some(count.saturating_add(grown)));
        for commands in &world.ran {
            prop_assert!(World::kept(commands).is_empty());
        }
    }

    /// 無いアイコンは失敗し、色表の並びに透けるアルファのアイコンは断る。
    #[test]
    fn refuses(present: bool) {
        let mut world = World::default();
        world.lists.insert(HANDLE, listed(0, Grain::Section(Depth::Indexed4), false));
        world.glyph = present.then(|| glyph(16, 0x80));
        let answer = world.drive::<ReplaceIcon>((ImageList(HANDLE), Index(u32::MAX), Hicon(5)));
        if present {
            prop_assert!(matches!(answer, Err(Halt::Refused(_))));
        } else {
            prop_assert_eq!(answer.map(|answer| (answer.value, answer.error.is_some())), Ok((NOT_ADDED, true)));
        }
    }

    /// 覆わないアイコンの透けない画素は色のまま。
    #[test]
    fn painting_keeps_solid_pixels(color: [u8; 4], back: [u8; 4]) {
        prop_assert_eq!(painted(Dab { color, cover: Cover::Solid, back }), color);
    }
}
