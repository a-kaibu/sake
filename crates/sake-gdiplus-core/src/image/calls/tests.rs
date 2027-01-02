//! 絵を尋ねる関数の性質。画素の表の値がそのまま出力先に書かれ、写しは画素を分け合う。

use proptest::prelude::*;
use sake_gdiplus_rules::loaded::{RawFormat, Resolution};
use sake_gdiplus_rules::pixel::format::PixelFormat;
use sake_gdiplus_rules::pixel::palette::Palette;
use sake_gdiplus_rules::graphics::{Graphics, Target};
use sake_gdiplus_rules::pixel::plane::Plane;
use sake_winapi::args::{Extent, GpGraphics, Number};
use sake_winapi::error::WinError;
use sake_winapi::step::{Operation, Step};

use sake_ordered::BTreeSet;

use super::*;
use crate::cases::GdiplusCase;
use crate::image::sheets::OnTurn;
use crate::image::create::{Create, CreateFromGraphics, Dispose, Discarded, create_from_gdi_dib};
use crate::image::leave::{Discard, leave, share};
use crate::image::raw::{get_image_bounds, get_raw_format};
use crate::image::sheets::Source;
use crate::image::sheets::Loan;
use crate::testing::{BASE, Mapped, PLACES};

mod frames;
mod lock;
mod write;

pub(crate) struct World {
    graphics: BTreeMap<u32, Graphics>,
    running: bool,
    pixels: BTreeSet<u32>,
    made: u32,
    images: BTreeMap<u32, Image>,
    sheets: Sheets,
    memory: Mapped,
}

impl World {
    /// 物の無い、起きている GDI+。
    pub(crate) fn new() -> World {
        World { graphics: BTreeMap::new(), running: true, pixels: BTreeSet::new(), made: 0, images: BTreeMap::new(), sheets: Sheets::default(), memory: Mapped::new(&[0; PLACES]) }
    }

    pub(crate) fn state(&mut self) -> State<'_> {
        State { running: self.running, pixels: &mut self.pixels, made: &mut self.made, graphics: &self.graphics, images: &mut self.images, sheets: &mut self.sheets, guest: self.memory.guest() }
    }

    fn told(&self, offset: u32) -> Option<u32> {
        self.memory.read(BASE.wrapping_add(offset))
    }
}

fn status(status: Status) -> Answer {
    Answer::new(status.code())
}

/// 32ARGB と 8 ビットの索引の画素の並びの番号。
const CODES: [u32; 2] = [0x0026_200a, 0x0003_0803];

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn an_image_tells_its_plane_and_palette(which in 0_usize..2, width in 1_u32..100, height in 1_u32..100, flags: u32, colors in prop::collection::vec(any::<u32>(), 0..5), which_raw in 0_usize..5) {
        let code = CODES.get(which).copied().unwrap_or(0);
        let Some(format) = PixelFormat::of(code) else { return Err(TestCaseError::fail("並びが無い")) };
        let plane = Plane { format, width, height, stride: 400, scan0: 0x4000 };
        let palette = Palette { flags, colors: colors.clone() };
        let all = [RawFormat::Memory, RawFormat::Bmp, RawFormat::Jpeg, RawFormat::Png, RawFormat::Gif];
        let raw = all.get(which_raw).copied().unwrap_or_default();
        let held = Sheet { plane, palette, loan: None, busy: Status::WrongState, users: 1, block: Some(0), flags: format.image_flags(), source: None, raw, written: false, resolution: Resolution::SCREEN, on_turn: OnTurn::Keeps, animation: None, cached: false, selected: false };
        let mut sheets = Sheets::default();
        sheets.held.insert(3, held);
        let mut world = World { graphics: BTreeMap::new(), running: true, pixels: BTreeSet::new(), made: 0, images: BTreeMap::from([(9, Image::of(3))]), sheets, memory: Mapped::new(&[7; PLACES]) };
        let image = GpImage(9);
        let out = Va::new(BASE);
        let asks: [(Ask, u32); 5] = [(get_image_width, width), (get_image_height, height), (get_image_pixel_format, code), (get_image_flags, format.image_flags()), (get_image_type, 1)];
        for (ask, expected) in asks {
            prop_assert_eq!(ask(world.state(), (image, out)), Ok(status(Status::Ok)));
            prop_assert_eq!(world.told(0), Some(expected));
            prop_assert_eq!(ask(world.state(), (GpImage(0), out)), Ok(status(Status::InvalidParameter)));
            prop_assert_eq!(ask(world.state(), (image, Va::new(0))), Ok(status(Status::InvalidParameter)));
            prop_assert_eq!(ask(world.state(), (GpImage(8), out)), Err(Halt::Refused(GdiplusCase::UnknownObject.into())));
        }
        let unit = Va::new(BASE.wrapping_add(16));
        prop_assert_eq!(get_image_bounds(world.state(), (image, out, unit)), Ok(status(Status::Ok)));
        let told = [0, 4, 8, 12, 16].map(|at| world.told(at));
        prop_assert_eq!(told, [Some(0), Some(0), Some(whole(width).bits()), Some(whole(height).bits()), Some(2)]);
        prop_assert_eq!(get_image_bounds(world.state(), (image, out, Va::new(0))), Ok(status(Status::InvalidParameter)));
        prop_assert_eq!(get_raw_format(world.state(), (image, out)), Ok(status(Status::Ok)));
        let guid = [0, 4, 8, 12].map(|at| world.told(at).map_or([0; 4], u32::to_le_bytes));
        let expected = raw.guid();
        prop_assert_eq!(guid.as_flattened(), expected.as_slice());
        prop_assert_eq!(get_raw_format(world.state(), (GpImage(0), out)), Ok(status(Status::InvalidParameter)));
        prop_assert_eq!(get_raw_format(world.state(), (image, Va::new(0))), Ok(status(Status::InvalidParameter)));
        let second = Va::new(BASE.wrapping_add(4));
        prop_assert_eq!(get_image_dimension(world.state(), (image, out, second)), Ok(status(Status::Ok)));
        prop_assert_eq!((world.told(0), world.told(4)), (Some(whole(width).bits()), Some(whole(height).bits())));
        prop_assert_eq!(get_image_dimension(world.state(), (image, out, Va::new(0))), Ok(status(Status::InvalidParameter)));

        let needed = palette_bytes(colors.len());
        prop_assert_eq!(get_image_palette_size(world.state(), (image, out)), Ok(status(Status::Ok)));
        prop_assert_eq!(world.told(0).map(host_len), Some(needed));
        let Ok(size) = u32::try_from(needed) else { return Ok(()) };
        prop_assert_eq!(get_image_palette(world.state(), (image, out, DataLength(size.wrapping_sub(1)))), Ok(status(Status::InvalidParameter)));
        prop_assert!(world.memory.put_words(BASE, &[0x0707_0707; 8]).is_some());
        prop_assert_eq!(get_image_palette(world.state(), (image, out, DataLength(size))), Ok(status(Status::Ok)));
        let count = u32::try_from(colors.len()).unwrap_or(0);
        if colors.is_empty() {
            prop_assert_eq!((world.told(0), world.told(4)), (Some(0x0707_0707), Some(0)));
        } else {
            prop_assert_eq!((world.told(0), world.told(4)), (Some(flags), Some(count)));
            for (offset, color) in (2_u32..).zip(&colors) {
                prop_assert_eq!(world.told(offset.wrapping_mul(4)), Some(*color));
            }
            prop_assert_eq!(get_image_palette(world.state(), (image, out, DataLength(size.wrapping_add(4)))), Ok(status(Status::InvalidParameter)));
        }

        prop_assert_eq!(clone_image(world.state(), (image, HandleOut::narrow(Va::new(0)))), Ok(status(Status::InvalidParameter)));
        prop_assert_eq!(clone_image(world.state(), (GpImage(0), HandleOut::narrow(out))), Ok(status(Status::InvalidParameter)));
        prop_assert_eq!(clone_image(world.state(), (image, HandleOut::narrow(out))), Ok(status(Status::Ok)));
        let copy = world.told(0);
        prop_assert_eq!(copy.and_then(|handle| world.images.get(&handle).copied()), Some(Image::of(3)));
        prop_assert_eq!(world.sheets.held.get(&3).map(|sheet| sheet.users), Some(2));
    }
}

/// 幅と高さ 3 の 32ARGB の絵を作る引数。
fn three(scan0: u32) -> (Extent, Extent, DataLength, Number, Va, HandleOut) {
    (Extent(3), Extent(3), DataLength(12), Number(0x0026_200a), Va::new(scan0), HandleOut::narrow(Va::new(BASE)))
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn an_image_is_made_shared_and_left(scan0 in prop_oneof![Just(0_u32), 0x4000_u32..0x5000], block in 0x9000_u32..0xa000, running: bool, extra in 0_u32..3, holds in 0_u32..3) {
        let mut world = World { graphics: BTreeMap::new(), running, pixels: BTreeSet::new(), made: 0, images: BTreeMap::new(), sheets: Sheets::default(), memory: Mapped::new(&[7; PLACES]) };
        let mut step = <Create as Operation>::start(world.state(), three(scan0))?;
        if !running {
            prop_assert_eq!(step, Step::Done(status(Status::NotInitialized)));
            return Ok(());
        }
        if scan0 == 0 {
            let Step::Ask(ask, next) = step else { return Err(TestCaseError::fail("確保を頼まない")) };
            prop_assert_eq!(&ask.0, &vec![36]);
            let failed = <Create as Operation>::resume(world.state(), next, None);
            prop_assert_eq!(failed, Ok(Step::Done(Answer::fail(WinError::NOT_ENOUGH_MEMORY, Status::InvalidParameter.code()))));
            prop_assert_eq!((world.told(0), world.images.len()), (Some(0), 0));
            step = <Create as Operation>::resume(world.state(), next, Some(vec![block]))?;
        }
        prop_assert_eq!(step, Step::Done(status(Status::Ok)));
        let Some(image) = world.told(0) else { return Err(TestCaseError::fail("ポインタが無い")) };
        let Some(key) = world.images.get(&image).map(|image| image.sheet) else { return Err(TestCaseError::fail("絵が無い")) };
        let owned = scan0 == 0;
        let expected = if owned { block } else { scan0 };
        prop_assert_eq!(world.sheets.held.get(&key).map(|sheet| (sheet.plane.scan0, sheet.block.is_some(), sheet.users)), Some((expected, owned, 1)));
        prop_assert_eq!(world.pixels.contains(&block), owned);

        let source = (holds > 0).then_some(Source { stream: 0x44, holds, file: None });
        if let Some(sheet) = world.sheets.held.get_mut(&key) {
            sheet.source = source;
        }
        for _ in 0..extra {
            prop_assert_eq!(share(&mut world.sheets, key), Ok(()));
        }
        for _ in 0..extra {
            prop_assert_eq!(leave(&mut world.sheets, &mut world.pixels, key), Ok(None));
        }
        let discard = Discard { block: owned.then_some(block), source };
        let asked = <Dispose as Operation>::start(world.state(), (GpImage(image),));
        if owned || source.is_some() {
            prop_assert_eq!(asked, Ok(Step::Ask(discard, Discarded)));
            prop_assert_eq!(<Dispose as Operation>::resume(world.state(), Discarded, ()), Ok(Step::Done(status(Status::Ok))));
        } else {
            prop_assert_eq!(asked, Ok(Step::Done(status(Status::Ok))));
        }
        prop_assert!(world.images.is_empty() && world.pixels.is_empty() && world.sheets.held.is_empty());
        prop_assert!(share(&mut world.sheets, key).is_err());
        prop_assert!(leave(&mut world.sheets, &mut world.pixels, key).is_err());
        prop_assert_eq!(<Dispose as Operation>::start(world.state(), (GpImage(0),)), Ok(Step::Done(status(Status::InvalidParameter))));
    }

    #[test]
    fn a_bitmap_is_refused_in_order(width in -2_i32..3, height in -2_i32..3, stride in 0_u32..9, scan0 in 0_u32..2, code in prop_oneof![Just(0x0026_200a_u32), Just(7_u32)]) {
        let mut world = World { graphics: BTreeMap::new(), running: true, pixels: BTreeSet::new(), made: 0, images: BTreeMap::new(), sheets: Sheets::default(), memory: Mapped::new(&[7; PLACES]) };
        let args = (Extent(width), Extent(height), DataLength(stride), Number(code), Va::new(scan0.wrapping_mul(0x4000)), HandleOut::narrow(Va::new(BASE)));
        let step = <Create as Operation>::start(world.state(), args);
        let invalid = Ok(Step::Done(status(Status::InvalidParameter)));
        if scan0 != 0 && stride == 0 {
            prop_assert_eq!(step, invalid);
            prop_assert_eq!(world.told(0), Some(0x0707_0707));
        } else if code == 7 || width == 0 || height == 0 || (scan0 != 0 && !stride.is_multiple_of(4)) || (scan0 == 0 && (width < 0 || height < 0)) {
            prop_assert_eq!(step, invalid);
            prop_assert_eq!(world.told(0), Some(0));
        } else if scan0 != 0 && (width < 0 || height < 0) {
            prop_assert_eq!(step, Err(Halt::Refused(GdiplusCase::NegativeSize.into())));
        } else {
            prop_assert!(step.is_ok());
            prop_assert_ne!(world.told(0), Some(0));
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn a_bitmap_is_made_for_a_graphics(width in 0_i32..3, height in 0_i32..3, block in 0x9000_u32..0xa000) {
        let mut world = World { graphics: BTreeMap::from([(1, Graphics::on(Target::Image(1)))]), running: true, pixels: BTreeSet::new(), made: 0, images: BTreeMap::new(), sheets: Sheets::default(), memory: Mapped::new(&[7; PLACES]) };
        let size = (Extent(width), Extent(height));
        let out = HandleOut::narrow(Va::new(BASE));
        let invalid = Ok(Step::Done(status(Status::InvalidParameter)));
        for (graphics, to) in [(1, HandleOut::narrow(Va::new(0))), (0, out)] {
            prop_assert_eq!(<CreateFromGraphics as Operation>::start(world.state(), (size.0, size.1, GpGraphics(graphics), to)), invalid.clone());
        }
        let step = <CreateFromGraphics as Operation>::start(world.state(), (size.0, size.1, GpGraphics(1), out));
        if width == 0 || height == 0 {
            prop_assert_eq!(step, invalid);
            prop_assert_eq!(world.told(0), Some(0));
            return Ok(());
        }
        let Ok(Step::Ask(ask, next)) = step else { return Err(TestCaseError::fail("確保を頼まない")) };
        prop_assert_eq!(ask.0.len(), 1);
        prop_assert_eq!(<CreateFromGraphics as Operation>::resume(world.state(), next, Some(vec![block])), Ok(Step::Done(status(Status::Ok))));
        prop_assert_eq!(world.sheets.held.get(&0).map(|sheet| (sheet.plane.scan0, sheet.plane.format, sheet.block)), Some((block, PixelFormat::Pargb32, Some(block))));
    }
}

/// 一つの値を書く関数。
type Ask = fn(State<'_>, (GpImage, Va)) -> Result<Answer, Halt>;

proptest! {
    #[test]
    fn a_dib_without_a_side_makes_nothing(width in 0_u32..3, height in 0_u32..3, running: bool) {
        let mut header: Vec<u8> = [40, width, height, 0x0018_0001].into_iter().flat_map(u32::to_le_bytes).collect();
        header.resize(PLACES, 0);
        let mut world = World { graphics: BTreeMap::new(), running, pixels: BTreeSet::new(), made: 0, images: BTreeMap::new(), sheets: Sheets::default(), memory: Mapped::new(&header) };
        let out = Va::new(BASE.wrapping_add(0x40));
        let answered = create_from_gdi_dib(world.state(), (Va::new(BASE), Va::new(0x4000), HandleOut::narrow(out)));
        let expected = if !running {
            Status::NotInitialized
        } else if width == 0 || height == 0 {
            Status::InvalidParameter
        } else {
            Status::Ok
        };
        prop_assert_eq!(answered, Ok(status(expected)));
        prop_assert_eq!(world.sheets.held.len(), usize::from(expected == Status::Ok));
    }

    #[test]
    fn a_resolution_is_kept_only_when_both_sides_are_positive(across in any::<u32>(), down in any::<u32>()) {
        let mut world = World::new();
        let format = PixelFormat::of(0x0026_200a).ok_or_else(|| TestCaseError::fail("並びが無い"))?;
        let plane = Plane { format, width: 1, height: 1, stride: 4, scan0: 0x4000 };
        let sheet = world.sheets.add(plane, Palette::default(), true).ok_or_else(|| TestCaseError::fail("絵を足せない"))?;
        world.images.insert(1, Image::of(sheet));
        let asked = [across, down].map(Real::from_bits);
        let answer = set_resolution(world.state(), (GpImage(1), asked[0], asked[1])).unwrap();
        let taken = asked.iter().all(|&side| Real::ZERO.below(side));
        prop_assert_eq!(answer, status(if taken { Status::Ok } else { Status::InvalidParameter }));
        get_horizontal_resolution(world.state(), (GpImage(1), Va::new(BASE))).unwrap();
        get_vertical_resolution(world.state(), (GpImage(1), Va::new(BASE.wrapping_add(4)))).unwrap();
        let held = if taken { [across, down] } else { [96_f32.to_bits(); 2] };
        prop_assert_eq!([world.told(0), world.told(4)], held.map(Some));
    }
}
