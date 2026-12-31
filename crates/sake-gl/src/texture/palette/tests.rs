//! 色の表の試験。値の照合は guest/glcoltab と guest/glpalidx (Windows 実機)。

use crate::texture::level::At;
use crate::texture::palette::Run;
use crate::texture::palette::Shaped;
use crate::texture::upload::Spot;
use crate::query::Ask;
use proptest::prelude::*;
use crate::command::Command;
use crate::error::GlError;
use crate::image::{Image, Packing, PixelFormat, Element};
use crate::pixel::Store;
use crate::texture::level::{Base, Internal, Level, Looks};
use crate::texture::palette::{Palette, Rewrite, Shape, table_image};
use crate::texture::tests::Loom;
use crate::texture::upload::tests::{RED, SCALED, TWO, level};
use crate::texture::upload::{Elements, Place, Rect, Size, Whole};
use crate::texture::{Proxy, Target};

const RGBA: u32 = 0x1908;
const RGB: u32 = 0x1907;
const INDEX8: u32 = 0x80e5;
const BYTES: Elements = Elements { format: RGBA, kind: 0x1401 };

/// 色の数が `width` で、番号 `at` の色の赤が `at` を `width` で割った表。
fn ramp(width: u32) -> Palette {
    let mut palette = Palette::new(RGBA, Shape { word: RGBA, width }.blank());
    let colors = (0..width).map(|at| [byte_of(at), 0.0, 0.0, 1.0]).collect::<Vec<_>>();
    palette.put(0, &colors, SCALED);
    palette
}

fn byte_of(at: u32) -> f32 {
    f32::from(u8::try_from(at % 256).unwrap()) / 255.0
}

/// 番号 `indices` の、横一列の番号の段。
fn indexed(word: u32, indices: &[u32]) -> Level {
    let width = u32::try_from(indices.len()).unwrap();
    let internal = Internal::new(word, true).unwrap();
    let mut level = Level::new(Looks { width, height: 1, border: 0, internal });
    level.put_indices(At { column: 0, row: 0 }, indices);
    level
}

fn red(color: Option<[f32; 4]>) -> u32 {
    let [red, ..] = color.unwrap();
    u32::from(crate::texture::level::byte(red))
}

/// 二次元のテクスチャの段 0 を、中の形式 `internal` の `width` x `height` にする。
fn loaded(internal: u32, [width, height]: [u32; 2]) -> Loom {
    let mut loom = Loom::new();
    let side = |length: u32| i32::try_from(length).unwrap();
    let format = if internal == INDEX8 { 0x1900 } else { RGBA };
    let (whole, _) = Whole::given(Target::Plane, Spot { word: TWO, level: 0 }, internal, Size { width: side(width), height: side(height), border: 0 }, Elements { format, kind: 0x1401 }, crate::texture::upload::Sides::Powers).unwrap();
    loom.context.load_texture(&mut loom.shared, Target::Plane, &whole, Level::new(whole.looks));
    loom
}

proptest! {
    #[test]
    fn parts_of_index_images_take_only_indices(is_indexed in any::<bool>(), x in -2i32..10, y in -2i32..10, width in -2i32..10, height in -2i32..10, given in prop::collection::vec(any::<u32>(), 8)) {
        let mut loom = loaded(if is_indexed { INDEX8 } else { RGBA }, [8, 4]);
        let rect = Rect { x, y, width, height };
        let part = loom.context.texture_part(&loom.shared, Target::Plane, TWO, 0, rect);
        let inside = x >= 0 && y >= 0 && width >= 0 && height >= 0 && x.saturating_add(width) <= 8 && y.saturating_add(height) <= 4;
        prop_assert_eq!(part.is_ok(), inside);
        let copied = loom.context.copied_part(&loom.shared, Target::Plane, TWO, 0, rect);
        prop_assert_eq!(copied, if is_indexed { Err(GlError::InvalidEnum) } else { part });
        let colour = loom.context.given_part(&loom.shared, Target::Plane, Spot { word: TWO, level: 0 }, rect, Elements { format: RGBA, kind: 0x1401 }).map(|(part, _)| part);
        prop_assert_eq!(colour, if is_indexed { Err(GlError::InvalidEnum) } else { part });
        if let (true, Ok(part)) = (is_indexed, part) {
            loom.context.put_texture_indices(&mut loom.shared, &part, 0, &given);
            let level = loom.context.textures.object(&loom.shared, Target::Plane).level(0).unwrap();
            let (left, bottom) = (x.cast_unsigned(), y.cast_unsigned());
            for column in 0..8u32 {
                // 渡した番号の数だけを、部分の左下から入れる。
                let at = column.checked_sub(left).and_then(|at| given.get(usize::try_from(at).unwrap()));
                let wanted = at.filter(|_| bottom < 4).map_or(0, |index| index.rem_euclid(256));
                prop_assert_eq!(level.index_at(At { column, row: bottom.min(3) }).map(u32::from), Some(wanted));
            }
        }
    }

    #[test]
    fn tables_answer_their_values(log in 0u32..10, word in prop_oneof![Just(TWO), Just(0xde0u32), Just(0x8063), Just(0x8064), any::<u32>()], name in prop_oneof![0x80d0u32..0x80e2, any::<u32>()]) {
        let mut loom = Loom::new();
        loom.context.load_table(&mut loom.shared, Target::Plane, ramp(1 << log));
        let wanted = if matches!(word, TWO | 0xde0 | 0x8063 | 0x8064) {
            let width = if word == TWO { 1 << log } else { 1 };
            match name {
                0x80d8 => Ok(0x1908),
                0x80d9 => Ok(width),
                0x80da..=0x80dd => Ok(8),
                _ => Err(GlError::InvalidEnum),
            }
        } else {
            Err(GlError::InvalidEnum)
        };
        prop_assert_eq!(loom.context.table_value(&loom.shared, Ask { of: word, name }), wanted);
    }

    #[test]
    fn indices_wrap_at_the_width_of_the_table(log in 0u32..12, index in any::<u16>()) {
        let width = 1 << log;
        let palette = ramp(width);
        prop_assert_eq!(red(palette.color(index)), u32::from(index).rem_euclid(width).rem_euclid(256));
    }

    #[test]
    fn images_of_indices_keep_their_low_bits(wide in any::<bool>(), indices in prop::collection::vec(any::<u32>(), 1..20), bound in 0u32..70_000) {
        let level = indexed(if wide { 0x80e7 } else { INDEX8 }, &indices);
        let held = |index: u32| if wide { index.rem_euclid(65536) } else { index.rem_euclid(256) };
        for (column, index) in (0u32..).zip(&indices) {
            prop_assert_eq!(level.index_at(At { column, row: 0 }).map(u32::from), Some(held(*index)));
        }
        prop_assert_eq!(level.index_at(At { column: u32::try_from(indices.len()).unwrap(), row: 0 }), None);
        prop_assert_eq!(level.is_within(bound), indices.iter().all(|index| held(*index) < bound));
    }

    #[test]
    fn tables_take_colour_formats_and_powers_of_two(width in any::<i32>(), internal in prop::sample::select(vec![0u32, 1, 2, 3, 4, 5, 0x1906, 0x1907, 0x1908, 0x1909, 0x190a, 0x2a10, 0x8049, 0x804f, 0x8050, 0x8056, 0x805b, 0x80e5])) {
        let colour = matches!(internal, 3 | 4 | 0x1907 | 0x1908 | 0x2a10 | 0x804f | 0x8050 | 0x8056 | 0x805b);
        let wanted = if !colour { Err(GlError::InvalidEnum) } else if width > 0 && width.count_ones() == 1 { Ok(Shape { word: internal, width: width.cast_unsigned() }) } else { Err(GlError::InvalidValue) };
        prop_assert_eq!(Shape::sized(internal, width), wanted);
    }

    #[test]
    fn parts_of_tables_are_checked(start in prop_oneof![-10i32..10, any::<i32>()], count in prop_oneof![-10i32..10, any::<i32>()]) {
        let mut loom = Loom::new();
        loom.context.load_table(&mut loom.shared, Target::Plane, ramp(4));
        let part = loom.context.table_part(&loom.shared, TWO, Run { start, count }, BYTES);
        let end = i64::from(start).saturating_add(i64::from(count));
        let wanted = if count <= 0 {
            Ok(Rewrite::Nothing)
        } else if end > i64::from(i32::MAX) {
            Ok(Rewrite::Outside)
        } else if end > 4 {
            Err(GlError::InvalidValue)
        } else if start < 0 {
            Ok(Rewrite::Outside)
        } else {
            let image = Image { width: count.cast_unsigned(), height: 1, format: PixelFormat::Rgba, packing: Packing::Elements(Element::UnsignedByte) };
            Ok(Rewrite::Put { target: Target::Plane, start: start.cast_unsigned(), image })
        };
        prop_assert_eq!(part, wanted);
    }
}

#[test]
fn tables_answer_their_shape() {
    let palette = Palette::new(RGB, Shape { word: RGB, width: 8 }.blank());
    assert_eq!((palette.shape(), palette.base(), palette.colors().looks().width), (Shape { word: RGB, width: 8 }, Base::Rgb, 8));
    assert_eq!(ramp(2).base(), Base::Rgba);
    assert_eq!([0x80d8, 0x80d9, 0x80da, 0x80dd, 0x80de, 0x80d7].map(|name| palette.shape().value(name)), [Ok(0x1907), Ok(8), Ok(8), Ok(8), Err(GlError::InvalidEnum), Err(GlError::InvalidEnum)]);
}

#[test]
fn unset_tables_are_one_white_entry() {
    let start = Palette::start();
    assert_eq!((start.shape(), start.color(9)), (Shape::START, Some([1.0; 4])));
    let loom = Loom::new();
    assert_eq!(loom.context.table_value(&loom.shared, Ask { of: TWO, name: 0x80d9 }), Ok(1));
    let (colors, image) = loom.context.shown_table(&loom.shared, TWO, BYTES).unwrap();
    assert_eq!((image.width, colors.texel(At { column: 0, row: 0 })), (1, Some([1.0; 4])));
    assert_eq!(indexed(INDEX8, &[7]).drawn(None, 0, 0), Some([1.0; 4]));
}

#[test]
fn parts_of_tables_are_replaced() {
    let mut loom = Loom::new();
    loom.context.put_table(&mut loom.shared, Target::Plane, 0, &[RED], SCALED);
    let (colors, _) = loom.context.shown_table(&loom.shared, TWO, BYTES).unwrap();
    assert_eq!(colors.texel(At { column: 0, row: 0 }), Some(RED));
    loom.context.load_table(&mut loom.shared, Target::Plane, ramp(4));
    loom.context.put_table(&mut loom.shared, Target::Plane, 2, &[RED], SCALED);
    let (colors, image) = loom.context.shown_table(&loom.shared, TWO, BYTES).unwrap();
    assert_eq!((image.width, [0, 1, 2, 3].map(|at| red(colors.texel(At { column: at, row: 0 })))), (4, [0, 1, 255, 3]));
}

#[test]
fn each_texture_has_its_own_table() {
    let mut loom = Loom::new();
    loom.apply(&Command::BindTexture(TWO, 5)).unwrap();
    loom.context.load_table(&mut loom.shared, Target::Plane, ramp(4));
    let width = |loom: &Loom, word: u32| loom.context.table_value(&loom.shared, Ask { of: word, name: 0x80d9 });
    assert_eq!([width(&loom, TWO), width(&loom, 0xde0)], [Ok(4), Ok(1)]);
    loom.apply(&Command::BindTexture(TWO, 6)).unwrap();
    assert_eq!(width(&loom, TWO), Ok(1));
    loom.apply(&Command::BindTexture(TWO, 5)).unwrap();
    assert_eq!(width(&loom, TWO), Ok(4));
}

#[test]
fn proxies_remember_the_shape() {
    let mut loom = Loom::new();
    let width = |loom: &Loom, word: u32| loom.context.table_value(&loom.shared, Ask { of: word, name: 0x80d9 });
    assert_eq!([width(&loom, 0x8063), width(&loom, 0x8064), width(&loom, 0x1234)], [Ok(1), Ok(1), Err(GlError::InvalidEnum)]);
    loom.context.try_table(Proxy::new(0x8064).unwrap(), Shape { word: RGB, width: 1 << 30 });
    assert_eq!([width(&loom, 0x8063), width(&loom, 0x8064), width(&loom, TWO)], [Ok(1), Ok(1 << 30), Ok(1)]);
}

#[test]
fn errors_of_tables_come_in_order() {
    let mut loom = Loom::new();
    let given = |loom: &Loom, word: u32, internal: u32, width: i32, format: u32| loom.context.given_table(word, Shaped { internal, width }, Elements { format, kind: 0x1401 }).map(|whole| (whole.place, whole.image.width));
    assert_eq!(given(&loom, 0x1234, 5, 3, 5), Err(GlError::InvalidEnum));
    assert_eq!(given(&loom, 0x1234, RGBA, 3, 5), Err(GlError::InvalidValue));
    assert_eq!(given(&loom, 0x1234, RGBA, 4, RGBA), Err(GlError::InvalidEnum));
    assert_eq!(given(&loom, TWO, RGBA, 4, RGBA), Ok((Place::Bound(Target::Plane), 4)));
    loom.apply(&Command::Begin(0)).unwrap();
    assert_eq!(given(&loom, TWO, RGBA, 4, RGBA), Err(GlError::InvalidOperation));
}

#[test]
fn tables_take_colour_images() {
    let taken = |format: u32, kind: u32| table_image(Elements { format, kind }, 3).map(|image| image.width);
    assert_eq!([0x1903, 0x1904, 0x1905, 0x1906, 0x1907, 0x1908, 0x80e0, 0x80e1].map(|format| taken(format, 0x1406)), [Ok(3); 8]);
    assert_eq!([0x1900, 0x1901, 0x1902, 0x1909, 0x190a, 5].map(|format| taken(format, 0x1401)), [Err(GlError::InvalidEnum); 6]);
    assert_eq!([taken(RGBA, 0x1a00), taken(RGBA, 0x140a)], [Err(GlError::InvalidEnum); 2]);
    assert_eq!(table_image(BYTES, -1).map(|image| image.width), Ok(0));
}

#[test]
fn indices_are_dressed_through_the_table() {
    let mut loom = Loom::new();
    let (whole, _) = Whole::given(Target::Plane, Spot { word: TWO, level: 0 }, INDEX8, Size { width: 2, height: 1, border: 0 }, Elements { format: 0x1900, kind: 0x1401 }, crate::texture::upload::Sides::Powers).unwrap();
    let mut image = Level::new(whole.looks);
    image.put_indices(At { column: 0, row: 0 }, &[1, 6]);
    loom.context.load_texture(&mut loom.shared, Target::Plane, &whole, image);
    let drawn = |loom: &Loom, column: u32| {
        let object = loom.context.textures.object(&loom.shared, Target::Plane);
        object.level(0).unwrap().drawn(object.palette.as_ref(), column, 0)
    };
    assert_eq!([0, 1].map(|column| drawn(&loom, column)), [Some([1.0; 4]); 2]);
    loom.context.load_table(&mut loom.shared, Target::Plane, ramp(4));
    assert_eq!([0, 1].map(|column| red(drawn(&loom, column))), [1, 2]);
    // 番号の段へは、番号でない画素も面の画素も入れない。
    let rect = Rect { x: 0, y: 0, width: 1, height: 1 };
    assert_eq!(loom.context.given_part(&loom.shared, Target::Plane, Spot { word: TWO, level: 0 }, rect, Elements { format: RGBA, kind: 0x1401 }).map(|_| ()), Err(GlError::InvalidEnum));
    assert_eq!(loom.context.copied_part(&loom.shared, Target::Plane, TWO, 0, rect).map(|_| ()), Err(GlError::InvalidEnum));
    let (part, _) = loom.context.given_part(&loom.shared, Target::Plane, Spot { word: TWO, level: 0 }, rect, Elements { format: 0x1900, kind: 0x1401 }).unwrap();
    loom.context.put_texture_indices(&mut loom.shared, &part, 0, &[3]);
    assert_eq!(red(drawn(&loom, 0)), 3);
    assert_eq!(level(RGBA, [1, 1], 0).index_at(At { column: 0, row: 0 }), None);
    let store = Store::START;
    assert_eq!(loom.context.change().indices(&Image { width: 2, height: 1, format: PixelFormat::ColorIndex, packing: Packing::Elements(Element::UnsignedByte) }, &store, &[9, 200], 0, 2), vec![9, 200]);
}
