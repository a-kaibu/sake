//! 絵の長方形から筆を作る。

use sake_gdiplus_rules::brush::{Brush, Image, Texture};
use sake_gdiplus_rules::pixel::format::PixelFormat;
use sake_gdiplus_rules::pixel::palette::Palette;
use sake_gdiplus_rules::pixel::plane::Plane;
use sake_ordered::BTreeSet;
use sake_winapi::args::{Coord, Extent, GpAttributes, GpImage};
use sake_winapi::error::WinError;
use sake_winapi::step::{Operation, Step};

use sake_gdiplus_rules::attributes::Attributes;

use super::*;
use crate::brush::calls::make::{CreateTexture, CreateTextureIa, CreateTextureIaI, CreateTexturePart, CreateTexturePartI};
use crate::brush::calls::sharing::State as Sharing;
use crate::cases::GdiplusCase;
use crate::image::sheets::Sheets;

/// 元の画素と、写しの置き場所。
const PIXELS: u32 = BASE + 0x40;
const COPY: u32 = BASE + 0x80;

struct Held {
    running: bool,
    world: World,
    images: BTreeMap<u32, Image>,
    sheets: Sheets,
    pixels: BTreeSet<u32>,
    attributes: BTreeMap<u32, Attributes>,
}

impl Held {
    fn new(running: bool) -> Option<Held> {
        let mut world = World::new();
        world.memory.put_words(PIXELS, &[1, 2, 3, 4, 5, 6, 7, 8, 9])?;
        let mut sheets = Sheets::default();
        let key = sheets.add(Plane { format: PixelFormat::Argb32, width: 3, height: 3, stride: 12, scan0: PIXELS }, Palette::default(), false)?;
        Some(Held { running, world, images: BTreeMap::from([(9, Image::of(key))]), sheets, pixels: BTreeSet::new(), attributes: BTreeMap::new() })
    }

    fn state(&mut self) -> Sharing<'_> {
        let world = &mut self.world;
        Sharing { running: self.running, made: &mut world.made, brushes: &mut world.brushes, images: &mut self.images, attributes: &self.attributes, sheets: &mut self.sheets, pixels: &mut self.pixels, guest: world.memory.guest() }
    }

    fn texture(&self) -> Option<Texture> {
        match self.world.brushes.get(&self.world.memory.read(BASE)?)? {
            Brush::Texture(texture) => Some(texture.clone()),
            Brush::Solid { .. } | Brush::Hatch { .. } | Brush::Line(_) | Brush::PathGradient(_) => None,
        }
    }
}

/// 確保を済ませて、作った筆を返す。
macro_rules! made {
    ($held:ident, $make:ident, $args:expr) => {{
        let step = <$make as Operation>::start($held.state(), $args);
        let Ok(Step::Ask(ask, next)) = step else { return Err(TestCaseError::fail(format!("確保を頼まない: {step:?}"))) };
        let done = <$make as Operation>::resume($held.state(), next, Some(vec![COPY]));
        prop_assert_eq!(done, Ok(Step::Done(status(Status::Ok))));
        ask.0
    }};
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn a_texture_brush_is_cut_from_an_image(x in 0_i16..2, y in 0_i16..2, wrap in 0_u32..5, running: bool) {
        let Some(mut held) = Held::new(running) else { return Err(TestCaseError::fail("並びが無い")) };
        let out = Va::new(BASE);
        let image = GpImage(9);
        if !running {
            let step = <CreateTexture as Operation>::start(held.state(), (image, EnumNumber(wrap), out));
            prop_assert_eq!(step, Ok(Step::Done(status(Status::NotInitialized))));
            return Ok(());
        }
        let size = made!(held, CreateTexture, (image, EnumNumber(wrap), out));
        prop_assert_eq!(size, vec![36]);
        let Some(whole) = held.texture() else { return Err(TestCaseError::fail("筆が無い")) };
        prop_assert_eq!((whole.wrap, whole.matrix), (wrap, Matrix::IDENTITY));
        let copy = held.sheets.held.get(&whole.image.sheet).map(|sheet| (sheet.plane.scan0, sheet.plane.format, sheet.users));
        prop_assert_eq!(copy, Some((COPY, PixelFormat::Pargb32, 1)));
        prop_assert!(held.pixels.contains(&COPY));

        let (left, top) = (i32::from(x), i32::from(y));
        let part = made!(held, CreateTexturePartI, (image, EnumNumber(wrap), Coord(left), Coord(top), Extent(2), Extent(2), out));
        prop_assert_eq!(part, vec![16]);
        let first = held.world.memory.read(PIXELS.wrapping_add(u32::try_from(top.wrapping_mul(12).wrapping_add(left.wrapping_mul(4))).unwrap_or(0)));
        prop_assert_eq!(held.world.memory.read(COPY).is_some(), first.is_some());
        let part = made!(held, CreateTexturePart, (image, EnumNumber(wrap), real(x), real(y), real(2), real(1), out));
        prop_assert_eq!(part, vec![8]);
        let tiled = made!(held, CreateTextureIa, (image, GpAttributes(0), real(x), real(y), real(1), real(1), out));
        prop_assert_eq!(tiled, vec![4]);
        prop_assert_eq!(held.texture().map(|texture| texture.wrap), Some(0));
        let tiled = made!(held, CreateTextureIaI, (image, GpAttributes(0), Coord(left), Coord(top), Extent(1), Extent(1), out));
        prop_assert_eq!(tiled, vec![4]);
        let refused = <CreateTextureIaI as Operation>::start(held.state(), (image, GpAttributes(1), Coord(0), Coord(0), Extent(1), Extent(1), out));
        prop_assert_eq!(refused, Err(Halt::Refused(GdiplusCase::UnknownObject.into())));
    }

    #[test]
    fn a_texture_brush_is_not_cut_from_a_bad_request(wrap in prop_oneof![Just(0_u32), Just(5_u32)], width in prop_oneof![Just(1_i32), Just(4_i32)]) {
        let Some(mut held) = Held::new(true) else { return Err(TestCaseError::fail("並びが無い")) };
        let out = Va::new(BASE);
        let args = (GpImage(9), EnumNumber(wrap), Coord(0), Coord(0), Extent(width), Extent(1), out);
        let step = <CreateTexturePartI as Operation>::start(held.state(), args);
        let bad = wrap == 5 || width == 4;
        if bad {
            prop_assert_eq!(step, Ok(Step::Done(status(Status::OutOfMemory))));
            prop_assert_eq!(held.world.memory.read(BASE), Some(0));
        } else {
            let Ok(Step::Ask(_, next)) = step else { return Err(TestCaseError::fail("確保を頼まない")) };
            let failed = <CreateTexturePartI as Operation>::resume(held.state(), next, None);
            prop_assert_eq!(failed, Ok(Step::Done(Answer::fail(WinError::NOT_ENOUGH_MEMORY, Status::OutOfMemory.code()))));
            prop_assert!(held.world.brushes.is_empty() && held.pixels.is_empty());
        }
        // GDI+ が画素を持てない大きさの長方形は、画素を読まずに OutOfMemory。
        let vast = Plane { format: PixelFormat::Argb32, width: 0x0200_0000, height: 1, stride: 4, scan0: PIXELS };
        let Some(key) = held.sheets.add(vast, Palette::default(), false) else { return Err(TestCaseError::fail("番号が無い")) };
        held.images.insert(11, Image::of(key));
        let step = <CreateTexture as Operation>::start(held.state(), (GpImage(11), EnumNumber(0), out));
        prop_assert_eq!(step, Ok(Step::Done(status(Status::OutOfMemory))));
        for (image, to) in [(GpImage(0), out), (GpImage(9), Va::new(0))] {
            let step = <CreateTexture as Operation>::start(held.state(), (image, EnumNumber(0), to));
            prop_assert_eq!(step, Ok(Step::Done(status(Status::InvalidParameter))));
        }
    }
}
