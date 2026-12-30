//! 絵を尋ねる関数の性質。画素の表の値がそのまま出力先に書かれ、写しは画素を分け合う。

use proptest::prelude::*;
use sake_gdiplus_rules::pixel::format::PixelFormat;
use sake_gdiplus_rules::pixel::palette::Palette;
use sake_gdiplus_rules::pixel::plane::Plane;

use super::*;
use crate::cases::GdiplusCase;
use crate::testing::{BASE, Mapped, PLACES};

struct World {
    made: u32,
    images: BTreeMap<u32, Image>,
    sheets: Sheets,
    memory: Mapped,
}

impl World {
    fn state(&mut self) -> State<'_> {
        State { made: &mut self.made, images: &mut self.images, sheets: &mut self.sheets, guest: self.memory.guest() }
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
    fn an_image_tells_its_plane_and_palette(which in 0_usize..2, width in 1_u32..100, height in 1_u32..100, flags: u32, colors in prop::collection::vec(any::<u32>(), 0..5)) {
        let code = CODES.get(which).copied().unwrap_or(0);
        let Some(format) = PixelFormat::of(code) else { return Err(TestCaseError::fail("並びが無い")) };
        let plane = Plane { format, width, height, stride: 400, scan0: 0x4000 };
        let palette = Palette { flags, colors: colors.clone() };
        let held = Sheet { plane, palette, loan: None, busy: Status::WrongState, users: 1, owned: true, source: None, resized: false };
        let mut sheets = Sheets::default();
        sheets.held.insert(3, held);
        let mut world = World { made: 0, images: BTreeMap::from([(9, Image { sheet: 3 })]), sheets, memory: Mapped::new(&[7; PLACES]) };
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

        prop_assert_eq!(clone_image(world.state(), (image, Va::new(0))), Ok(status(Status::InvalidParameter)));
        prop_assert_eq!(clone_image(world.state(), (GpImage(0), out)), Ok(status(Status::InvalidParameter)));
        prop_assert_eq!(clone_image(world.state(), (image, out)), Ok(status(Status::Ok)));
        let copy = world.told(0);
        prop_assert_eq!(copy.and_then(|handle| world.images.get(&handle).copied()), Some(Image { sheet: 3 }));
        prop_assert_eq!(world.sheets.held.get(&3).map(|sheet| sheet.users), Some(2));
    }
}

/// 一つの値を書く関数。
type Ask = fn(State<'_>, (GpImage, Va)) -> Result<Answer, Halt>;
