//! 画素の貸し出しと返却と、色の並びの変換。

use sake_gdiplus_rules::pixel::convert::Way;
use sake_winapi::args::{Flags, Number};

use super::write::{COPY, PIXELS, world};
use super::*;
use crate::image::lock::{LockBits, Returning, UnlockBits, inside};
use crate::image::turn::{Side, reads_as, turn_area};

/// 32ARGB と 24RGB の並びの番号。
const ARGB: u32 = 0x0026_200a;
const RGB: u32 = 0x0002_1808;
/// 長方形の置き場所。
const RECT: u32 = BASE + 0x20;

fn lock(flags: u32, code: u32, rect: u32) -> (GpImage, Va, Flags, Number, Va) {
    (GpImage(9), Va::new(rect), Flags(flags), Number(code), Va::new(BASE))
}

fn described(world: &World) -> Option<[u32; 6]> {
    let mut words = [0; 6];
    for (index, word) in (0_u32..).zip(words.iter_mut()) {
        *word = world.told(index.wrapping_mul(4))?;
    }
    Some(words)
}

fn loan_of(world: &World, key: u32) -> Option<Loan> {
    world.sheets.held.get(&key).and_then(|sheet| sheet.loan)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn a_rectangle_is_turned_between_formats(colors in prop::collection::vec(any::<u32>(), 9)) {
        let mut memory = Mapped::new(&[0; PLACES]);
        prop_assert!(memory.put_words(PIXELS, &colors).is_some());
        let argb = Plane { format: PixelFormat::Argb32, width: 3, height: 3, stride: 12, scan0: PIXELS };
        let rgb = Plane { format: PixelFormat::Rgb24, width: 3, height: 3, stride: 12, scan0: COPY };
        let side = |plane| Side { plane, corner: (0, 0), palette: Palette::default() };
        prop_assert!(reads_as(PixelFormat::Rgb24, (PixelFormat::Argb32, &Palette::default())));
        prop_assert!(!reads_as(PixelFormat::Cmyk32, (PixelFormat::Argb32, &Palette::default())));
        let turned = turn_area(&mut memory.guest(), Way::Read, (&side(argb), &side(rgb)), sake_geom::Size { width: 3, height: 3 });
        prop_assert_eq!(turned, Ok(true));
        let low = |value: Option<u32>| value.map(|value| value & 0x00ff_ffff);
        prop_assert_eq!(low(memory.read(COPY)), low(colors.first().copied()));
        let before = memory.clone();
        let refused = turn_area(&mut memory.guest(), Way::Read, (&side(argb), &side(Plane { format: PixelFormat::Cmyk32, ..rgb })), sake_geom::Size { width: 3, height: 3 });
        prop_assert_eq!(refused, Ok(false));
        prop_assert!(memory == before);
        prop_assert!(memory.put_words(COPY, &[0x5a5a_5a5a]).is_some());
        let narrow = Plane { format: PixelFormat::Index4, stride: 4, ..rgb };
        let target = Side { plane: narrow, corner: (1, 0), palette: Palette::of(PixelFormat::Index4) };
        let written = turn_area(&mut memory.guest(), Way::Write, (&side(argb), &target), sake_geom::Size { width: 1, height: 1 });
        prop_assert_eq!(written, Ok(true));
        prop_assert_eq!(memory.read(COPY).map(|word| word & 0xfff0), Some(0x5a50));
    }

    #[test]
    fn a_lock_hands_out_the_pixels(x in 0_u32..3, y in 0_u32..3, lent: bool, users in 1_u32..3) {
        let Some(mut world) = world(users, Status::Win32Error, lent) else { return Err(TestCaseError::fail("並びが無い")) };
        prop_assert!(world.memory.put_words(RECT, &[x, y, 1, 1]).is_some());
        prop_assert!(world.memory.put_words(PIXELS, &[0x0101_0101; 9]).is_some());
        let mut step = <LockBits as Operation>::start(world.state(), lock(0, ARGB, RECT)).map_err(|halt| TestCaseError::fail(format!("{halt:?}")))?;
        if users == 2 {
            let Step::Ask(_, next) = step else { return Err(TestCaseError::fail("確保を頼まない")) };
            step = <LockBits as Operation>::resume(world.state(), next, Some(vec![COPY])).map_err(|halt| TestCaseError::fail(format!("{halt:?}")))?;
        }
        let key = u32::from(users == 2);
        let base = if users == 2 { COPY } else { PIXELS };
        if lent && users == 1 {
            prop_assert_eq!(step, Step::Done(status(Status::Win32Error)));
            return Ok(());
        }
        prop_assert_eq!(step, Step::Done(status(Status::Ok)));
        let start = base.wrapping_add(y.wrapping_mul(12)).wrapping_add(x.wrapping_mul(4));
        prop_assert_eq!(described(&world), Some([1, 1, 12, ARGB, start, 0]));
        prop_assert_eq!(loan_of(&world, key), Some(Loan { x, y, height: 1 }));
        let again = <LockBits as Operation>::start(world.state(), lock(0, ARGB, RECT));
        let busy = if users == 2 { Status::WrongState } else { Status::Win32Error };
        prop_assert_eq!(again, Ok(Step::Done(status(busy))));
    }

    #[test]
    fn a_bad_lock_is_refused(flags in prop_oneof![Just(0x1_0000_u32), Just(0_u32), Just(0xffff_u32)], code in prop_oneof![Just(ARGB), Just(5_u32)], width in prop_oneof![Just(1_u32), Just(4_u32)]) {
        let Some(mut world) = world(1, Status::WrongState, false) else { return Err(TestCaseError::fail("並びが無い")) };
        prop_assert!(world.memory.put_words(RECT, &[0, 0, width, 1]).is_some());
        // 呼び元の置き場所を使う印 (0xffff は含む) のための、記述の置き場所の番地と行の幅。
        prop_assert!(world.memory.put_words(BASE, &[0, 0, 12, 0, COPY, 0]).is_some());
        let bad = flags > 0xffff || code == 5 || width == 4;
        let step = <LockBits as Operation>::start(world.state(), lock(flags, code, RECT));
        let expected = if bad { Status::InvalidParameter } else { Status::Ok };
        prop_assert_eq!(step, Ok(Step::Done(status(expected))));
        prop_assert_eq!(loan_of(&world, 0).is_some(), !bad);
        let nowhere = <LockBits as Operation>::start(world.state(), (GpImage(9), Va::new(0), Flags(0), Number(ARGB), Va::new(0)));
        prop_assert_eq!(nowhere, Ok(Step::Done(status(Status::InvalidParameter))));
    }

    #[test]
    fn a_block_lock_converts(mine: bool, x in 0_u32..2) {
        let Some(mut world) = world(1, Status::WrongState, false) else { return Err(TestCaseError::fail("並びが無い")) };
        prop_assert!(world.memory.put_words(RECT, &[x, 0, 2, 3]).is_some());
        prop_assert!(world.memory.put_words(PIXELS, &[0x0030_2010; 9]).is_some());
        prop_assert!(world.memory.put_words(BASE, &[0, 0, 8, 0, COPY, 0]).is_some());
        let flags = if mine { 5 } else { 1 };
        let step = <LockBits as Operation>::start(world.state(), lock(flags, RGB, RECT)).map_err(|halt| TestCaseError::fail(format!("{halt:?}")))?;
        if mine {
            prop_assert_eq!(step, Step::Done(status(Status::Ok)));
            prop_assert_eq!(described(&world), Some([2, 3, 8, RGB, COPY, 5]));
        } else {
            let Step::Ask(ask, next) = step else { return Err(TestCaseError::fail("確保を頼まない")) };
            prop_assert_eq!(ask.0, vec![24]);
            let failed = <LockBits as Operation>::resume(world.state(), next.clone(), None);
            prop_assert_eq!(failed, Ok(Step::Done(Answer::fail(WinError::NOT_ENOUGH_MEMORY, Status::OutOfMemory.code()))));
            prop_assert_eq!(loan_of(&world, 0), None);
            let done = <LockBits as Operation>::resume(world.state(), next, Some(vec![COPY]));
            prop_assert_eq!(done, Ok(Step::Done(status(Status::Ok))));
            prop_assert_eq!(described(&world), Some([2, 3, 8, RGB, COPY, 0x1_0001]));
            prop_assert!(world.pixels.contains(&COPY));
        }
        prop_assert_eq!(world.memory.read(COPY).map(|word| word & 0x00ff_ffff), Some(0x0030_2010));
        prop_assert!(loan_of(&world, 0).is_some());
    }

    #[test]
    fn an_unlock_writes_the_block_back(color in 0_u32..0x0100_0000, write: bool, width in prop_oneof![Just(3_u32), Just(4_u32)]) {
        let Some(mut world) = world(1, Status::WrongState, false) else { return Err(TestCaseError::fail("並びが無い")) };
        let data = Va::new(BASE);
        prop_assert_eq!(<UnlockBits as Operation>::start(world.state(), (GpImage(9), Va::new(0))), Ok(Step::Done(status(Status::InvalidParameter))));
        prop_assert_eq!(<UnlockBits as Operation>::start(world.state(), (GpImage(9), data)), Ok(Step::Done(status(Status::Win32Error))));
        prop_assert_eq!(world.sheets.held.get(&0).map(|sheet| sheet.busy), Some(Status::Win32Error));
        let flags = if write { 3 } else { 1 };
        let step = <LockBits as Operation>::start(world.state(), lock(flags, RGB, 0));
        let Ok(Step::Ask(_, next)) = step else { return Err(TestCaseError::fail("確保を頼まない")) };
        prop_assert_eq!(<LockBits as Operation>::resume(world.state(), next, Some(vec![COPY])), Ok(Step::Done(status(Status::Ok))));
        prop_assert!(world.memory.put_words(COPY, &[color]).is_some());
        let foreign = [3, 3, 12, RGB, COPY.wrapping_add(4), 0x1_0000 | flags];
        prop_assert!(world.memory.put_words(BASE, &foreign).is_some());
        let refused = <UnlockBits as Operation>::start(world.state(), (GpImage(9), data));
        prop_assert_eq!(refused, Err(Halt::Refused(GdiplusCase::UnknownReturn.into())));
        prop_assert!(world.memory.put_words(BASE, &[width, 3, 12, RGB, COPY, 0x1_0000 | flags]).is_some());
        let answer = <UnlockBits as Operation>::start(world.state(), (GpImage(9), data));
        if write && width == 4 {
            prop_assert_eq!(answer, Err(Halt::Refused(GdiplusCase::ReturnOutside.into())));
            return Ok(());
        }
        let returned = Returning(Status::Ok);
        prop_assert_eq!(answer, Ok(Step::Ask(Discard { block: Some(COPY), source: None }, returned)));
        prop_assert_eq!(<UnlockBits as Operation>::resume(world.state(), returned, ()), Ok(Step::Done(status(Status::Ok))));
        prop_assert!(world.pixels.is_empty());
        prop_assert_eq!(loan_of(&world, 0), None);
        let expected = if write { color } else { 0 };
        prop_assert_eq!(world.memory.read(PIXELS).map(|word| word & 0x00ff_ffff), Some(expected));
    }

    #[test]
    fn only_rectangles_inside_are_lent(x in 0_u32..5, y in 0_u32..5, width in 0_u32..5, height in 0_u32..5) {
        let plane = Plane { format: PixelFormat::Argb32, width: 3, height: 3, stride: 12, scan0: PIXELS };
        let fits = width > 0 && height > 0 && x.wrapping_add(width) <= 3 && y.wrapping_add(height) <= 3;
        prop_assert_eq!(inside(&plane, [x, y, width, height]), fits.then_some((Loan { x, y, height }, width)));
    }
}
