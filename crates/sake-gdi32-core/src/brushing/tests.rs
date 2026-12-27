//! ブラシの模様の画素と、装置のビットマップを塗った結果。

use core::num::NonZeroU32;

use kome::{InstanceId, ProcessId};
use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_winapi::guest::Guest;
use sake_winapi::step::Halt;

use super::*;
use crate::canvas::fake::Fake;
use crate::canvas::{Pixels, target};
use crate::colorref::ColorRef;
use crate::dash::ChosenPen;
use crate::dc::{Attributes, Hgdi};
use crate::state::{Bitmap, ChosenFont, DcState, Device, Format, Made, Spare, Surface};
use crate::surface::{Area, Depth, Region};
use crate::tools::Brush;

const BITMAP: Hgdi = Hgdi(7);
const TILE: Hgdi = Hgdi(9);

fn device(width: u32, height: u32, format: Format, pixels: Vec<Rgb>) -> Device {
    Device { width, height, format, pixels, spare: Spare::Zero }
}

/// 黒い `width` x `height` の装置のビットマップと、`tile` の模様。
fn one(width: u32, height: u32, tile: Tile) -> Fake {
    let pixels = vec![BLACK; usize::try_from(width.wrapping_mul(height)).expect("小さい絵")];
    let mut canvas = Fake::default();
    canvas.put(BITMAP, Bitmap::Device(device(width, height, Format::Screen, pixels)));
    canvas.put_tile(TILE, tile);
    canvas
}

fn dc() -> DcState {
    DcState::new(Made {
        surface: Surface::Bitmap(BITMAP),
        brush: Hgdi(1),
        palette: Hgdi(2),
        pen: ChosenPen::new(Hgdi(3)),
        attributes: Attributes::new(Hgdi(4)),
        font: ChosenFont::new(Hgdi(5)),
        system: None,
    })
}

fn process() -> ProcessId {
    ProcessId::saved(1, NonZeroU32::MIN, InstanceId::new(1))
}

fn colors(canvas: &Fake) -> &[Rgb] {
    match canvas.bitmap(BITMAP) {
        Some(Bitmap::Device(device)) => &device.pixels,
        Some(Bitmap::Default | Bitmap::Dib(_) | Bitmap::Artwork(_)) | None => &[],
    }
}

/// 任意の色の 2x2 の模様。
fn checker(words: [u32; 4]) -> Tile {
    let pixels = words.iter().map(|word| {
        let [blue, green, red, _] = word.to_le_bytes();
        Rgb { red, green, blue }
    });
    Tile::of_device(&device(2, 2, Format::Screen, pixels.collect()))
}

fn rect(right: u32, bottom: u32) -> Area {
    Area { left: 0, top: 0, right: right.into(), bottom: bottom.into() }
}

/// 8x8 の黒い絵の左上 `width` x `height` を塗った後の色。
fn painted_with(tile: Tile, width: u32, height: u32, run: impl FnOnce(&mut Fake, &mut Guest<'_>, &Target) -> Result<(), Halt>) -> Vec<Rgb> {
    let mut canvas = one(8, 8, tile);
    let mut found = target(&canvas, &dc()).expect("描ける DC");
    found.clip = Region::rect(rect(width, height));
    let mut memory = BTreeMap::new();
    run(&mut canvas, &mut Guest::new(&mut memory, process()), &found).expect("塗れる");
    colors(&canvas).to_vec()
}

/// `inside` の画素だけが `color` になった 8x8 の絵かを確かめる。
fn check(found: &[Rgb], width: u32, height: u32, color: impl Fn(u32, u32) -> Rgb) -> Result<(), TestCaseError> {
    for (at, pixel) in (0u32..).zip(found) {
        let (x, y) = (at % 8, at / 8);
        prop_assert_eq!(*pixel, if x < width && y < height { color(x, y) } else { BLACK }, "({}, {})", x, y);
    }
    Ok(())
}

proptest! {
    /// PATCOPY は clip の中だけを一色にし、WHITENESS はブラシを見ずに白にする。中空のブラシは何も塗らない。
    #[test]
    fn a_solid_fill_stays_inside_the_clip(width in 1u32..=8, height in 1u32..=8, value in 0u32..0x0100_0000) {
        let [red, green, blue, _] = value.to_le_bytes();
        let color = Rgb { red, green, blue };
        let brush = Brush::Solid(ColorRef::new(value));
        let tile = checker([0; 4]);
        let found = painted_with(tile.clone(), width, height, |canvas, guest, at| fill(canvas, guest, at, &at.clip, brush, 0xF0));
        check(&found, width, height, |_, _| color)?;
        let white = painted_with(tile.clone(), width, height, |canvas, guest, at| fill(canvas, guest, at, &at.clip, Brush::Hollow, 0xFF));
        check(&white, width, height, |_, _| WHITE)?;
        let hollow = painted_with(tile.clone(), width, height, |canvas, guest, at| fill(canvas, guest, at, &at.clip, Brush::Hollow, 0xF0));
        check(&hollow, 0, 0, |_, _| BLACK)?;
        // 図形の中の塗りは DC の ROP2 (作ったときは R2_COPYPEN) で混ぜる。
        let shape = painted_with(tile, width, height, |canvas, guest, at| fill_shape(canvas, guest, at, rect(8, 8), brush));
        check(&shape, width, height, |_, _| color)?;
    }

    /// 装置のビットマップの模様は、原点から繰り返して並ぶ。
    #[test]
    fn a_tile_repeats_from_the_origin(words in any::<[u32; 4]>(), width in 1u32..=8, height in 1u32..=8) {
        let tile = checker(words);
        let found = painted_with(tile, width, height, |canvas, guest, at| fill(canvas, guest, at, &at.clip, Brush::Tile(TILE), 0xF0));
        check(&found, width, height, |x, y| {
            let [blue, green, red, _] = words[usize::try_from((y % 2).wrapping_mul(2).wrapping_add(x % 2)).expect("4 より小さい")].to_le_bytes();
            Rgb { red, green, blue }
        })?;
    }

    /// paint は面の中の画素だけを順に呼び、呼び手の誤りはそのまま返して何も書かない。
    #[test]
    fn paint_passes_the_callers_error_on(width in 1u32..=8, height in 1u32..=8, stop_at in 0u32..64) {
        let mut canvas = one(8, 8, checker([0; 4]));
        let found = target(&canvas, &dc()).expect("描ける DC");
        let mut memory = BTreeMap::new();
        let mut calls = 0u32;
        let answer = paint(&mut canvas, &mut Guest::new(&mut memory, process()), &found.pixels, rect(width, height), |_, _, _| {
            calls = calls.wrapping_add(1);
            if calls > stop_at { Err("stop") } else { Ok(0x00FF_FFFF) }
        }, |_| "halt");
        let cells = width.wrapping_mul(height);
        prop_assert_eq!(answer, if stop_at < cells { Err("stop") } else { Ok(()) });
        if stop_at < cells {
            check(colors(&canvas), 0, 0, |_, _| BLACK)?;
        } else {
            check(colors(&canvas), width, height, |_, _| WHITE)?;
        }
    }

    /// 1 ビットの模様は白と黒の画素を覚え、描くときの文字と背景の色で塗る。
    #[test]
    fn a_mono_tile_takes_the_dc_colors(bits in any::<[bool; 4]>(), text in 0u32..0x0100_0000, back in 0u32..0x0100_0000) {
        let pixels = bits.iter().map(|white| if *white { WHITE } else { BLACK }).collect();
        let tile = Tile::of_device(&device(2, 2, Format::Mono, pixels));
        let canvas = one(8, 8, tile.clone());
        let mut found = target(&canvas, &dc()).expect("描ける DC");
        found.dc.attributes.replace(crate::dc::Value::Text, text);
        found.dc.attributes.replace(crate::dc::Value::Background, back);
        let cells = tile_cells(&canvas, &tile, &Inks::of(&found.pixels), &found).expect("色を選べる");
        let word = |value: u32| {
            let [red, green, blue, _] = value.to_le_bytes();
            u32::from_le_bytes([blue, green, red, 0])
        };
        let expected: Vec<u32> = bits.iter().map(|white| word(if *white { back } else { text })).collect();
        prop_assert_eq!(cells, expected);
    }

    /// 色表の無い 8 ビットの面へは写せない。直の色の面へはどの色も [`to_raw`] の値になる。
    #[test]
    fn transferred_needs_a_table_for_indexed_surfaces(red: u8, green: u8, blue: u8) {
        let color = Rgb { red, green, blue };
        prop_assert!(transferred(color, Depth::Rgb32, Depth::Indexed8, &[]).is_err());
        prop_assert_eq!(transferred(color, Depth::Rgb32, Depth::Rgb32, &[]), Ok(u32::from_le_bytes([blue, green, red, 0])));
        prop_assert_eq!(white_of(Depth::Indexed8, &[]), None);
        let canvas = one(1, 1, checker([0; 4]));
        let found = target(&canvas, &dc()).expect("描ける DC");
        prop_assert_eq!(ink(&canvas, &found, ColorRef::new(u32::from_le_bytes([red, green, blue, 0]))), Ok(color));
        let mono = Pixels::Device { bitmap: BITMAP, layout: found.pixels.layout(), format: Format::Mono };
        let stored = u32::from_le_bytes([blue, green, red, 0]);
        prop_assert_eq!(Inks::of(&found.pixels).stored(stored), stored);
        prop_assert_eq!(Inks::of(&mono).stored(stored), if stored == 0 { 0 } else { 0x00FF_FFFF });
        prop_assert_eq!(painted(&[true, false], color, WHITE), vec![0x00FF_FFFF, u32::from_le_bytes([blue, green, red, 0])]);
    }
}
