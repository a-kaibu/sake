//! テクスチャの画像の試験。値の照合は guest/gltexel・gltexread と kikizake (Windows 実機)。

use crate::frame::Dims;
use crate::texture::level::At;
use crate::texture::upload::Elements;
use crate::texture::upload::Spot;
use crate::query::Ask;
use crate::command::Command;
use crate::context::Context;
use crate::error::GlError;
use crate::format::Number;
use crate::image::{Element, Image, Packing, PixelFormat};
use crate::light::Scales;
use crate::pixel::Store;
use crate::texture::{INVERSE, Target};
use crate::texture::level::{Internal, Keep, Level, Looks, Offered};
use crate::texture::tests::Loom;
use crate::texture::upload::{Part, Place, Rect, Shown, Size, Whole, inside, numbered, span};
use crate::value::Value;

/// 成分が 8 ビットずつの面の、倍率を往復する渡し方。
pub(in crate::texture) const SCALED: Offered = Offered { scales: Scales::EIGHT, plain: None };

/// 倍率を往復した値。
fn trip(value: f32) -> f32 {
    let [value, ..] = SCALED.scales.round_trip([value; 4]);
    value
}

/// GL_TEXTURE_2D。
pub(in crate::texture) const TWO: u32 = 0xde1;
/// GL_RGBA の、バイトの画像。
const BYTES: Elements = Elements { format: 0x1908, kind: 0x1401 };

impl Loom {
    /// 段 `level` を、中の形式 `internal` の `width` x `height` の色 `colors` にする。
    pub(in crate::texture) fn load(&mut self, level: i32, internal: u32, [width, height]: [i32; 2], colors: &[[f32; 4]]) {
        let (whole, _) = Whole::given(Target::Plane, Spot { word: TWO, level }, internal, Size { width, height, border: 0 }, BYTES).unwrap();
        let mut image = Level::new(whole.looks);
        for (row, colors) in (0..).zip(colors.chunks(usize::try_from(width).unwrap())) {
            image.put(At { column: 0, row }, colors, SCALED);
        }
        self.context.load_texture(&mut self.shared, Target::Plane, &whole, image);
    }

    fn texel(&self, column: u32, row: u32) -> Option<[f32; 4]> {
        self.context.textures.object(&self.shared, Target::Plane).level(0)?.texel(At { column, row })
    }
}

pub(in crate::texture) fn level(internal: u32, [width, height]: [u32; 2], border: u32) -> Level {
    Level::new(Looks { width, height, border, internal: Internal::new(internal, false).unwrap() })
}

pub(in crate::texture) const RED: [f32; 4] = [1.0, 0.0, 0.0, 1.0];
pub(in crate::texture) const BLUE: [f32; 4] = [0.0, 0.0, 1.0, 1.0];

#[test]
fn images_are_kept_as_their_format() {
    let kept = |internal: u32, color: [f32; 4]| {
        let mut image = level(internal, [1, 1], 0);
        assert_eq!((image.looks().width, image.texel(At { column: 0, row: 0 })), (1, Some([0.0; 4])));
        image.put(At { column: 0, row: 0 }, &[color], SCALED);
        image.texel(At { column: 0, row: 0 }).unwrap()
    };
    assert_eq!(kept(4, [1.5, 0.5, -1.0, 1.0]).map(|part| (part * 255.0).round()), [255.0, 128.0, 0.0, 255.0]);
    let half = 0.5 * 255.0 * INVERSE;
    assert_eq!(kept(0x1909, [0.5, 1.0, 1.0, 1.0]), [half, 0.0, 0.0, 0.0]);
    assert_eq!(kept(0x1906, [0.5; 4]), [0.0, 0.0, 0.0, half]);
    assert_eq!(kept(0x190a, [0.5; 4]), [half, 0.0, 0.0, half]);
    assert_eq!(kept(0x8054, [0.5; 4]), [half, half, half, 0.0]);
    // 成分の並びの同じ画像のときだけ、倍率を通らない。
    let mut image = level(0x805b, [2, 1], 0);
    image.put(At { column: 0, row: 0 }, &[[0.9; 4]], Offered { plain: Some(PixelFormat::Rgba), ..SCALED });
    image.put(At { column: 1, row: 0 }, &[[0.9; 4]], SCALED);
    assert_eq!([0, 1].map(|column| image.texel(At { column, row: 0 })), [0.9, trip(0.9)].map(|part| Some([part; 4])));
    assert_ne!(trip(0.9).to_bits(), 0.9f32.to_bits());
    assert_eq!([4, 0x805b, 0x8045].map(|word| Internal::new(word, false).unwrap().keep), [Keep::Bytes, Keep::Floats, Keep::Floats]);
    assert_eq!([Internal::new(5, false), Internal::new(0x80e5, false)], [Err(GlError::InvalidEnum), Err(GlError::InvalidOperation)]);
    // 番号の画像は番号の表を引く。
    let loom = Loom::new();
    let change = loom.context.change();
    let image = |format: PixelFormat| Image { width: 2, height: 1, format, packing: Packing::Elements(Element::UnsignedByte) };
    assert_eq!(change.texels(&image(PixelFormat::ColorIndex), &Store::START, &[0, 3], 0, 2), [[0.0; 4]; 2]);
    assert_eq!(change.texels(&image(PixelFormat::Rgba), &Store::START, &[255, 0, 0, 255], 0, 2), [RED]);
}

#[test]
fn images_are_checked_in_order() {
    let given = |word: u32, level: i32, internal: u32, [width, height, border]: [i32; 3], kind: Elements| Whole::given(Target::Plane, Spot { word, level }, internal, Size { width, height, border }, kind).map(|(whole, _)| whole.looks.inner());
    assert_eq!(given(TWO, 0, 4, [6, 4, 1], BYTES), Ok([4, 2]));
    assert_eq!(given(0xde0, 99, 99, [3, 3, 3], Elements::from([0, 0])), Err(GlError::InvalidEnum));
    assert_eq!(given(TWO, 99, 99, [3, 3, 3], Elements::from([0x1902, 0x1401])), Err(GlError::InvalidEnum));
    assert_eq!(given(TWO, 0, 4, [4, 4, 0], Elements::from([0x1908, 0x1a00])), Err(GlError::InvalidEnum));
    assert_eq!(given(TWO, 11, 99, [3, 3, 3], BYTES), Err(GlError::InvalidValue));
    assert_eq!(given(TWO, 0, 99, [3, 3, 3], BYTES), Err(GlError::InvalidEnum));
    for size in [[4, 4, 2], [3, 4, 0], [5, 4, 1], [-1, 4, 0], [2048, 4, 0]] {
        assert_eq!(given(TWO, 0, 4, size, BYTES), Err(GlError::InvalidValue));
    }
    let copied = |word: u32, internal: u32| Whole::copied(Target::Plane, Spot { word, level: 0 }, internal, Size { width: 4, height: 4, border: 0 }).map(|whole| whole.looks.inner());
    assert_eq!([copied(TWO, 0x1908), copied(TWO, 4), copied(0x8064, 0x1908), copied(TWO, 0x80e5)], [Ok([4, 4]), Err(GlError::InvalidEnum), Err(GlError::InvalidEnum), Err(GlError::InvalidOperation)]);
    assert_eq!([numbered(0), numbered(10), numbered(11), numbered(-1)], [Ok(0), Ok(10), Err(GlError::InvalidValue), Err(GlError::InvalidValue)]);
    assert_eq!([inside(0, 0), inside(8, 0), inside(10, 1), inside(1, 1), inside(6, 0)], [Ok(0), Ok(8), Ok(8), Err(GlError::InvalidValue), Err(GlError::InvalidValue)]);
}

#[test]
fn numbers_of_index_surfaces_are_told() {
    let image = |format: PixelFormat| Image { width: 1, height: 1, format, packing: Packing::Elements(Element::UnsignedByte) };
    let told = |context: &Context| [None, Some(&image(PixelFormat::ColorIndex)), Some(&image(PixelFormat::Rgba))].map(|image| context.takes_numbers(image));
    let mut numbered = Context::new(Number::new(29).unwrap().format(), Dims { width: 8, height: 8 });
    assert_eq!([told(&Loom::new().context), told(&numbered)], [[false; 3], [true, true, false]]);
    numbered.groups.transfer.index_offset = 1;
    assert_eq!(told(&numbered), [true, false, false]);
}

#[test]
fn images_are_read_back() {
    let mut loom = Loom::new();
    let shown = |loom: &Loom, level: i32, kind: Elements| loom.context.shown_texture(&loom.shared, Spot { word: TWO, level }, kind).map(|found| match found {
        Shown::Read(_, _, image) => Some((image.width, image.height)),
        Shown::Empty | Shown::Past => None,
    });
    assert_eq!([shown(&loom, 0, Elements::from([0x1900, 0x1401])), shown(&loom, 11, Elements::from([0, 0])), shown(&loom, 0, Elements::from([0, 0]))], [Ok(None), Err(GlError::InvalidValue), Err(GlError::InvalidEnum)]);
    loom.load(0, 0x1909, [2, 1], &[[1.0; 4], [0.0; 4]]);
    assert_eq!([shown(&loom, 0, BYTES), shown(&loom, 0, Elements::from([0x1900, 0x1401])), shown(&loom, 0, Elements::from([0x1900, 0x1a00]))], [Ok(Some((2, 1))), Err(GlError::InvalidOperation), Err(GlError::InvalidEnum)]);
    fn level_zero(loom: &Loom, format: u32, kind: u32) -> Result<Shown<'_>, GlError> {
        loom.context.shown_texture(&loom.shared, Spot { word: TWO, level: 0 }, Elements { format, kind })
    }
    let read = |loom: &Loom, format: u32| {
        let Ok(Shown::Read(level, _, image)) = level_zero(loom, format, 0x1401) else { panic!("読めない") };
        let mut bytes = [9; 8];
        level.read(&loom.context.reading(), &image.format, Element::UnsignedByte, false, 0, &mut bytes);
        bytes
    };
    assert_eq!(read(&loom, 0x1908), [255, 0, 0, 255, 0, 0, 0, 255]);
    assert_eq!(read(&loom, 0x1909), [255, 0, 9, 9, 9, 9, 9, 9]);
    loom.load(0, 4, [2, 1], &[[0.6, 0.6, 0.0, 0.2], [0.2, 0.2, 0.0, 0.4]]);
    assert_eq!((read(&loom, 0x1908), read(&loom, 0x190a)), ([153, 153, 0, 51, 51, 51, 0, 102], [255, 51, 102, 102, 9, 9, 9, 9]));
    // 成分の並びのまま読む単精度の数だけが、倍率を通らない。GL_BGRA の単精度はバイトを 255 で割る。
    let numbers = |loom: &Loom, format: u32| {
        let Ok(Shown::Read(level, _, image)) = level_zero(loom, format, 0x1406) else { panic!("読めない") };
        let mut bytes = [0; 4];
        level.read(&loom.context.reading(), &image.format, Element::Float, false, 0, &mut bytes);
        f32::from_le_bytes(bytes)
    };
    loom.load(0, 0x805b, [1, 1], &[[0.9; 4]]);
    assert_eq!([0x1908, 0x1903].map(|format| numbers(&loom, format)), [trip(0.9), trip(trip(0.9))]);
    loom.load(0, 4, [1, 1], &[[230.0 / 255.0; 4]]);
    assert_eq!([0x1908, 0x80e1].map(|format| numbers(&loom, format).to_bits()), [0x3f66_e6e8, 0x3f66_e6e7]);
    loom.apply(&Command::Begin(0)).unwrap();
    assert_eq!(shown(&loom, 0, BYTES), Err(GlError::InvalidOperation));
}

#[test]
fn parts_of_images_are_replaced() {
    let mut loom = Loom::new();
    let rect = |x: i32, y: i32, width: i32, height: i32| Rect { x, y, width, height };
    let part = |loom: &Loom, at: Rect| loom.context.texture_part(&loom.shared, Target::Plane, TWO, 0, at);
    assert_eq!(part(&loom, rect(0, 0, 0, 0)), Err(GlError::InvalidValue));
    loom.load(0, 4, [4, 2], &[BLUE; 8]);
    let found = part(&loom, rect(1, 1, 2, 1)).unwrap();
    let Part { width, height, .. } = found;
    assert_eq!((width, height), (2, 1));
    assert_eq!(level(4, [6, 4], 1).looks().inner(), [4, 2]);
    loom.context.put_texture(&mut loom.shared, &found, 0, &[RED; 2], SCALED);
    assert_eq!([(0, 1), (1, 1), (2, 1), (3, 1), (1, 0), (4, 0)].map(|(column, row)| loom.texel(column, row)), [Some(BLUE), Some(RED), Some(RED), Some(BLUE), Some(BLUE), None]);
    for wrong in [rect(-1, 0, 1, 1), rect(3, 0, 2, 1), rect(0, 0, 1, 3), rect(0, 0, -1, 1)] {
        assert_eq!(part(&loom, wrong), Err(GlError::InvalidValue));
    }
    let given = |kind: Elements| loom.context.given_part(&loom.shared, Target::Plane, Spot { word: TWO, level: 0 }, rect(0, 0, 4, 2), kind).map(|(_, image)| (image.width, image.height));
    assert_eq!([given(BYTES), given(Elements::from([0x1900, 0x1401]))], [Ok((4, 2)), Ok((4, 2))]);
    assert_eq!([span(-1, 2, 6, 1), span(4, 1, 6, 1), span(5, 1, 6, 1), span(i32::MAX, i32::MAX, 6, 1)], [Ok((0, 2)), Ok((5, 1)), Err(GlError::InvalidValue), Err(GlError::InvalidValue)]);
}

#[test]
fn proxies_answer_without_an_image() {
    let mut loom = Loom::new();
    let read = |loom: &Loom, target: u32, name: u32| loom.context.level_value(&loom.shared, Ask { of: target, name }, 0).map(|values| values.into_iter().map(Value::integer).collect::<Vec<_>>());
    let give = |loom: &mut Loom, width: i32| {
        let (whole, _) = Whole::given(Target::Plane, Spot { word: 0x8064, level: 0 }, 0x805b, Size { width, height: 2, border: 0 }, BYTES).unwrap();
        let Place::Proxy(proxy) = whole.place else { panic!("確かめるだけの先") };
        assert_eq!(whole.place.target(), Target::Plane);
        loom.context.try_texture(proxy, &whole);
    };
    give(&mut loom, 4);
    assert_eq!([0x1000, 0x1001, 0x1003, 0x805c, 0x8060].map(|name| read(&loom, 0x8064, name)), [4, 2, 0x805b, 24, 0].map(|value| Ok(vec![value])));
    assert_eq!([0x1000, 0x1003].map(|name| read(&loom, TWO, name)), [0, 1].map(|value| Ok(vec![value])));
    give(&mut loom, 4096);
    assert_eq!([0x1000, 0x1003].map(|name| read(&loom, 0x8064, name)), [0, 0].map(|value| Ok(vec![value])));
    assert_eq!([read(&loom, 1, 0x1000), read(&loom, TWO, 1)], [Err(GlError::InvalidEnum), Err(GlError::InvalidEnum)]);
    assert_eq!(Place::new(1), Err(GlError::InvalidEnum));
}

#[test]
fn fast_images_are_read_out_of_order() {
    let mut loom = Loom::new();
    let image = |format: PixelFormat, element: Element| Image { width: 1, height: 1, format, packing: Packing::Elements(element) };
    let order = |loom: &Loom, keep: Keep| [PixelFormat::Rgba, PixelFormat::Bgr, PixelFormat::Rgb, PixelFormat::Bgra].map(|format| loom.context.hurried(&image(format, Element::UnsignedByte), keep));
    assert_eq!(order(&loom, Keep::Bytes), [Some(vec![3, 0, 1, 2]), Some(vec![2, 1, 0]), None, None]);
    assert_eq!(order(&loom, Keep::Floats), [const { None }; 4]);
    assert_eq!(loom.context.hurried(&image(PixelFormat::Rgba, Element::Float), Keep::Bytes), None);
    loom.context.groups.transfer.map_color = true;
    assert_eq!(order(&loom, Keep::Bytes), [const { None }; 4]);
}

/// 乱数の入力で性質を確かめる。
mod random {
    use crate::frame::Dims;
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
    use crate::texture::upload::{NewLevel, Place, Rect, Shown, Size, Whole};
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
            let (whole, _) = Whole::given(Target::Plane, Spot { word: 0x8064, level: 0 }, 4, Size { width: size[0], height: size[1], border: 0 }, BYTES).unwrap();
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
            let context = Context::new(format, Dims { width: 8, height: 8 });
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
}
