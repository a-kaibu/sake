//! 画素とパレットを書く関数。分け合う画素は、書く前に分かれる。

use sake_gdiplus_rules::pixel::convert::color_of;
use sake_winapi::args::{Color, Coord};

use super::*;
use crate::image::pixel::{PutPixel, SetPalette, get_pixel};

/// 画素の置き場所と、確保される置き場所。
pub(super) const PIXELS: u32 = BASE + 0x40;
pub(super) const COPY: u32 = BASE + 0x80;

/// 一辺 3 の 32ARGB の画素を `users` 個の絵が分け合う状態。絵のポインタは 9 と 10。
pub(super) fn world(users: u32, busy: Status, lent: bool) -> Option<World> {
    let format = PixelFormat::of(0x0026_200a)?;
    let plane = Plane { format, width: 3, height: 3, stride: 12, scan0: PIXELS };
    let loan = lent.then_some(Loan { x: 0, y: 0, height: 1 });
    let held = Sheet { plane, palette: Palette::default(), loan, busy, users, block: None, flags: plane.format.image_flags(), source: None, raw: RawFormat::Memory, written: false, resolution: Resolution::of_meters([2835, 2835]), animation: None, cached: false, selected: false };
    let mut sheets = Sheets::default();
    sheets.held.insert(0, held);
    sheets.made = 1;
    let images = BTreeMap::from([(9, Image::of(0)), (10, Image::of(0))]);
    Some(World { graphics: BTreeMap::new(), running: true, pixels: BTreeSet::new(), made: 0, images, sheets, memory: Mapped::new(&[0; PLACES]) })
}

fn pixel_at(world: &World, base: u32, x: u32, y: u32) -> Option<u32> {
    world.memory.read(base.wrapping_add(y.wrapping_mul(12)).wrapping_add(x.wrapping_mul(4)))
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn a_pixel_is_put_and_read_back(x in -1_i32..5, y in -1_i32..5, argb: u32, lent: bool) {
        let Some(mut world) = world(1, Status::WrongState, lent) else { return Err(TestCaseError::fail("並びが無い")) };
        let inside = (0..3).contains(&x) && (0..3).contains(&y);
        let put = <PutPixel as Operation>::start(world.state(), (GpImage(9), Coord(x), Coord(y), Color(argb)));
        let expected = if lent { Status::WrongState } else if inside { Status::Ok } else { Status::InvalidParameter };
        prop_assert_eq!(put, Ok(Step::Done(status(expected))));
        let written = !lent && inside;
        if written {
            prop_assert_eq!(pixel_at(&world, PIXELS, x.cast_unsigned(), y.cast_unsigned()), Some(argb));
        } else {
            prop_assert!(world.memory == Mapped::new(&[0; PLACES]));
        }
        let got = get_pixel(world.state(), (GpImage(9), Coord(x), Coord(y), Va::new(BASE)));
        prop_assert_eq!(got, Ok(status(expected)));
        if written {
            prop_assert_eq!(world.told(0), Some(argb));
        }
        prop_assert_eq!(get_pixel(world.state(), (GpImage(9), Coord(0), Coord(0), Va::new(0))), Ok(status(Status::InvalidParameter)));
        prop_assert_eq!(get_pixel(world.state(), (GpImage(0), Coord(0), Coord(0), Va::new(BASE))), Ok(status(Status::InvalidParameter)));
        prop_assert!(color_of(PixelFormat::Argb32, u64::from(argb), &Palette::default()).is_some());
    }

    #[test]
    fn a_shared_image_is_split_before_writing(argb: u32, lent: bool) {
        let Some(mut world) = world(2, Status::Win32Error, lent) else { return Err(TestCaseError::fail("並びが無い")) };
        prop_assert!(world.memory.put_words(PIXELS, &[1, 2, 3, 4, 5, 6, 7, 8, 9]).is_some());
        let args = (GpImage(9), Coord(1), Coord(2), Color(argb));
        let step = <PutPixel as Operation>::start(world.state(), args).map_err(|halt| TestCaseError::fail(format!("{halt:?}")))?;
        let Step::Ask(ask, next) = step else { return Err(TestCaseError::fail("確保を頼まない")) };
        prop_assert_eq!(ask.0, vec![36]);
        let failed = <PutPixel as Operation>::resume(world.state(), next.clone(), None);
        prop_assert_eq!(failed, Ok(Step::Done(Answer::fail(WinError::NOT_ENOUGH_MEMORY, Status::GenericError.code()))));
        prop_assert_eq!(world.images.get(&9).copied(), Some(Image::of(0)));
        let done = <PutPixel as Operation>::resume(world.state(), next, Some(vec![COPY]));
        // 分かれた画素は貸し出していない。
        prop_assert_eq!(done, Ok(Step::Done(status(Status::Ok))));
        prop_assert_eq!(world.images.get(&9).copied(), Some(Image::of(1)));
        prop_assert_eq!(world.sheets.held.get(&0).map(|sheet| sheet.users), Some(1));
        prop_assert_eq!(world.sheets.held.get(&1).map(|sheet| (sheet.users, sheet.block, sheet.resolution, sheet.plane.scan0)), Some((1, Some(COPY), Resolution::of_meters([2835, 2835]), COPY)));
        prop_assert!(world.pixels.contains(&COPY));
        prop_assert_eq!(pixel_at(&world, PIXELS, 1, 2), Some(8));
        prop_assert_eq!(pixel_at(&world, COPY, 1, 2), Some(argb));
        prop_assert_eq!(pixel_at(&world, COPY, 2, 2), Some(9));
    }

    #[test]
    fn a_palette_is_replaced(users in 1_u32..3, flags: u32, colors in prop::collection::vec(any::<u32>(), 1..6), count in prop_oneof![Just(0_u32), Just(257_u32)], lent: bool) {
        let Some(mut world) = world(users, Status::WrongState, lent) else { return Err(TestCaseError::fail("並びが無い")) };
        let at = Va::new(BASE);
        let length = u32::try_from(colors.len()).unwrap_or(0);
        prop_assert!(world.memory.put_words(BASE, &[flags, length]).is_some());
        prop_assert!(world.memory.put_words(BASE + 8, &colors).is_some());
        for args in [(GpImage(0), at), (GpImage(9), Va::new(0))] {
            prop_assert_eq!(<SetPalette as Operation>::start(world.state(), args), Ok(Step::Done(status(Status::InvalidParameter))));
        }
        let mut step = <SetPalette as Operation>::start(world.state(), (GpImage(9), at)).map_err(|halt| TestCaseError::fail(format!("{halt:?}")))?;
        if users == 2 {
            let Step::Ask(_, next) = step else { return Err(TestCaseError::fail("確保を頼まない")) };
            step = <SetPalette as Operation>::resume(world.state(), next, Some(vec![COPY])).map_err(|halt| TestCaseError::fail(format!("{halt:?}")))?;
        }
        prop_assert_eq!(step, Step::Done(status(Status::Ok)));
        let key = world.images.get(&9).map(|image| image.sheet);
        let held = key.and_then(|key| world.sheets.held.get(&key)).map(|sheet| sheet.palette.clone());
        prop_assert_eq!(held, Some(Palette { flags, colors }));
        prop_assert!(world.memory.put_words(BASE, &[flags, count]).is_some());
        prop_assert_eq!(<SetPalette as Operation>::start(world.state(), (GpImage(9), at)), Ok(Step::Done(status(Status::InvalidParameter))));
    }
}
