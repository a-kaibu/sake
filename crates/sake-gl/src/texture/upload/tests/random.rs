//! 乱数の入力で性質を確かめる。

use crate::texture::upload::Spot;
use proptest::prelude::*;

use super::{BYTES, TWO};
use crate::command::Command;
use crate::context::Context;
use crate::error::GlError;
use crate::query::Ask;
use crate::format::Number;
use crate::image::{Element, Image, Packing, PixelFormat};
use crate::texture::Target;
use crate::texture::level::Keep;
use crate::texture::tests::Loom;
use crate::texture::upload::{NewLevel, Place, Rect, Shown, Sides, Size, Whole};
use crate::value::Value;

fn formats() -> impl Strategy<Value = PixelFormat> {
    prop_oneof![Just(PixelFormat::Rgba), Just(PixelFormat::Bgr), Just(PixelFormat::Rgb), Just(PixelFormat::Bgra), Just(PixelFormat::ColorIndex), Just(PixelFormat::Luminance)]
}

fn image(format: PixelFormat) -> Image {
    Image { width: 1, height: 1, format, packing: Packing::Elements(Element::UnsignedByte) }
}

fn scaled(bias: f32) -> Loom {
    Loom::new().with(&[Command::PixelTransfer(0xd15, bias)])
}

proptest! {
    #[test]
    fn borders_and_sizes_are_checked(width in -4i32..8, height in -4i32..8, border in -2i32..4) {
        let level = NewLevel { target: Target::Plane, word: TWO, level: 0, internal: 4, size: Size { width, height, border } };
        let checked = Whole::sizing(&level, BYTES);
        let fine = (0..=1).contains(&border) && width >= 0 && height >= 0;
        prop_assert_eq!(checked, if fine { Ok(()) } else { Err(GlError::InvalidValue) });
    }

    /// 代理の面は、受けた大きさを覚える。
    #[test]
    fn proxies_remember_the_tried_size(width in 0u32..8, height in 0u32..8) {
        let size = [1i32 << width, 1i32 << height];
        let mut loom = Loom::new();
        let (whole, _) = Whole::given(Target::Plane, Spot { word: 0x8064, level: 0 }, 4, Size { width: size[0], height: size[1], border: 0 }, BYTES, Sides::Powers).unwrap();
        let Ok(Place::Proxy(proxy)) = Place::new(0x8064) else { return Err(TestCaseError::fail("代理の語")) };
        loom.context.try_texture(proxy, &whole);
        let told = [0x1000, 0x1001].map(|name| loom.context.level_value(&loom.shared, Ask { of: 0x8064, name }, 0));
        prop_assert_eq!(told, size.map(|side| Ok(vec![Value::Int(side)])));
    }

    #[test]
    fn rows_replace_only_their_own_texels(row in 0i32..4, part in 0.0f32..=1.0) {
        let mut loom = Loom::new();
        loom.load(0, 0x8058, [4, 4], &[[0.0; 4]; 16]);
        let place = loom.context.texture_part(&loom.shared, Target::Plane, TWO, 0, Rect { x: 0, y: row, width: 4, height: 1 }).unwrap();
        let offered = loom.context.offered(None);
        loom.context.put_texture(&mut loom.shared, &place, 0, &[[part; 4]; 4], offered);
        for y in 0..4u32 {
            let [value, ..] = loom.texel(2, y).unwrap();
            if i32::try_from(y).unwrap() == row {
                prop_assert!((value - part).abs() <= 1.0 / 255.0);
            } else {
                prop_assert_eq!(value.to_bits(), 0);
            }
        }
    }

    /// 色を変えないときだけ、画像の並びを覚え、速く写す。
    #[test]
    fn plain_images_are_offered_as_they_are(format in formats(), bias in prop_oneof![Just(0.0f32), Just(0.5f32)]) {
        let loom = scaled(bias);
        let plain = bias == 0.0;
        let image = image(format);
        prop_assert_eq!(loom.context.offered(Some(&image)).plain, plain.then_some(format));
        let order = match format {
            PixelFormat::Rgba => Some(vec![3, 0, 1, 2]),
            PixelFormat::Bgr => Some(vec![2, 1, 0]),
            PixelFormat::ColorIndex | PixelFormat::StencilIndex | PixelFormat::DepthComponent | PixelFormat::Red | PixelFormat::Green | PixelFormat::Blue | PixelFormat::Alpha | PixelFormat::Rgb | PixelFormat::Luminance | PixelFormat::LuminanceAlpha | PixelFormat::Bgra => None,
        };
        prop_assert_eq!(loom.context.hurried(&image, Keep::Bytes), order.filter(|_| plain));
        prop_assert_eq!(loom.context.hurried(&image, Keep::Floats), None);
    }

    #[test]
    fn only_index_surfaces_take_numbers(number in 1u32..=24) {
        let format = Number::new(number).unwrap().format();
        let context = Context::new(format, sake_geom::Size { width: 8, height: 8 });
        let takes = context.takes_numbers(None);
        prop_assert_eq!(takes, context.takes_numbers(Some(&image(PixelFormat::ColorIndex))));
        prop_assert!(!context.takes_numbers(Some(&image(PixelFormat::Rgba))));
    }

    #[test]
    fn missing_levels_are_shown_empty(level in 0i32..6) {
        let mut loom = Loom::new();
        loom.load(0, 0x1908, [1, 1], &[[1.0; 4]]);
        let shown = loom.context.shown_texture(&loom.shared, Spot { word: TWO, level }, BYTES).unwrap();
        prop_assert_eq!(matches!(shown, Shown::Empty), level != 0);
    }
}
