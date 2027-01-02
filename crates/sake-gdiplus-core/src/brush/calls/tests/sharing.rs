//! 絵の筆の写しと削除と、筆の絵の取り出し。

use sake_winapi::portable::HandleOut;
use sake_gdiplus_rules::brush::{Brush, Hatch, Image, Texture};
use sake_gdiplus_rules::pixel::format::PixelFormat;
use sake_gdiplus_rules::pixel::palette::Palette;
use sake_gdiplus_rules::pixel::plane::Plane;
use sake_ordered::BTreeSet;
use sake_winapi::step::{Operation, Step};

use super::*;
use crate::brush::calls::sharing::{self, Delete, clone_brush, get_texture_image};
use crate::cases::GdiplusCase;
use crate::image::create::Discarded;
use crate::image::leave::Discard;
use crate::image::sheets::Sheets;

/// 絵の属性の無い表。
static NONE: BTreeMap<u32, sake_gdiplus_rules::attributes::Attributes> = BTreeMap::new();

fn state<'a>(world: &'a mut World, images: &'a mut BTreeMap<u32, Image>, sheets: &'a mut Sheets, pixels: &'a mut BTreeSet<u32>) -> sharing::State<'a> {
    sharing::State { running: true, made: &mut world.made, brushes: &mut world.brushes, images, attributes: &NONE, sheets, pixels, guest: world.memory.guest() }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn a_texture_brush_shares_its_image(block in 0x9000_u32..0xa000, wrap in 0_u32..5, solid: u32) {
        let mut world = World::new();
        let (mut images, mut sheets, mut pixels) = (BTreeMap::new(), Sheets::default(), BTreeSet::from([block]));
        let plane = Plane { format: PixelFormat::Pargb32, width: 2, height: 2, stride: 8, scan0: block };
        let Some(sheet) = sheets.add(plane, Palette::default(), true) else { return Err(TestCaseError::fail("番号が無い")) };
        let image = Image::of(sheet);
        world.brushes.insert(900, Brush::Texture(Texture { image, wrap, matrix: Matrix::IDENTITY }));
        world.brushes.insert(901, Brush::Solid { color: solid });
        world.brushes.insert(902, Brush::Hatch { color: solid, hatch: Hatch { style: 1, fore: solid, back: 0 } });
        let texture = GpBrush(900);
        let out = Va::new(BASE);

        prop_assert_eq!(clone_brush(state(&mut world, &mut images, &mut sheets, &mut pixels), (texture, HandleOut::narrow(Va::new(0)))), Ok(status(Status::InvalidParameter)));
        prop_assert_eq!(get_texture_image(state(&mut world, &mut images, &mut sheets, &mut pixels), (texture, Va::new(0))), Ok(status(Status::InvalidParameter)));
        prop_assert_eq!(clone_brush(state(&mut world, &mut images, &mut sheets, &mut pixels), (GpBrush(0), HandleOut::narrow(out))), Ok(status(Status::InvalidParameter)));
        for other in [GpBrush(901), GpBrush(902)] {
            let refused = get_texture_image(state(&mut world, &mut images, &mut sheets, &mut pixels), (other, out));
            prop_assert_eq!(refused, Err(Halt::Refused(GdiplusCase::AnotherBrush.into())));
        }
        prop_assert_eq!(sheets.held.get(&sheet).map(|held| held.users), Some(1));

        prop_assert_eq!(clone_brush(state(&mut world, &mut images, &mut sheets, &mut pixels), (texture, HandleOut::narrow(out))), Ok(status(Status::Ok)));
        let copy = GpBrush(world.told(BASE));
        prop_assert_eq!(world.brush(copy), world.brush(texture));
        prop_assert_eq!(get_texture_image(state(&mut world, &mut images, &mut sheets, &mut pixels), (texture, out)), Ok(status(Status::Ok)));
        let taken = world.told(BASE);
        prop_assert_eq!(images.get(&taken), Some(&image));
        prop_assert_eq!(sheets.held.get(&sheet).map(|held| held.users), Some(3));
        images.remove(&taken);
        prop_assert_eq!(sheets.held.get_mut(&sheet).map(|held| held.users = 2), Some(()));

        for other in [GpBrush(901), GpBrush(902), copy] {
            let done = <Delete as Operation>::start(state(&mut world, &mut images, &mut sheets, &mut pixels), (other,));
            prop_assert_eq!(done, Ok(Step::Done(status(Status::Ok))));
        }
        let last = <Delete as Operation>::start(state(&mut world, &mut images, &mut sheets, &mut pixels), (texture,));
        prop_assert_eq!(last, Ok(Step::Ask(Discard { block: Some(block), source: None }, Discarded)));
        let resumed = <Delete as Operation>::resume(state(&mut world, &mut images, &mut sheets, &mut pixels), Discarded, ());
        prop_assert_eq!(resumed, Ok(Step::Done(status(Status::Ok))));
        prop_assert!(world.brushes.is_empty() && sheets.held.is_empty() && pixels.is_empty());
        let null = <Delete as Operation>::start(state(&mut world, &mut images, &mut sheets, &mut pixels), (GpBrush(0),));
        prop_assert_eq!(null, Ok(Step::Done(status(Status::InvalidParameter))));
    }
}
