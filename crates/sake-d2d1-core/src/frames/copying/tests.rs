use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_vector::form::{DPI, Format, PREMULTIPLIED};
use sake_vector::image::Image;

use sake_vector::real::Real;

use super::*;
use crate::bitmaps::mapping::Mapping;
use crate::bitmaps::Shape;
use crate::canvases::{Place, Target};
use crate::cases::D2d1Case;

/// 1 番地の描画先と、2 番地の描いた画素と、3 番地の写し先。
struct World {
    target: Target,
    drawn: Image,
    copy: Image,
}

impl Targets for World {
    fn drawn(&mut self, at: u32) -> Option<&mut Target> {
        (at == 1).then_some(&mut self.target)
    }
}

impl Bitmaps for World {
    fn surfaced(&self, _: u32) -> Result<bool, Halt> {
        Ok(false)
    }

    fn forget(&mut self) {}

    fn mapping(&self, _: u32) -> Result<Mapping, Halt> {
        Ok(Mapping::Unmappable)
    }

    fn set_mapped(&mut self, _: u32, _: Option<u32>) {}

    fn shape(&self, at: u32) -> Result<Shape, Halt> {
        let image = match at {
            2 => &self.drawn,
            3 => &self.copy,
            _ => return Err(refused(D2d1Case::NotObject)),
        };
        Ok(Shape { pixels: image.pixels(), format: image.format(), scale: [Real::ONE; 2], dots: [DPI; 2] })
    }

    fn image(&mut self, at: u32) -> Result<&mut Image, Halt> {
        match at {
            2 => Ok(&mut self.drawn),
            3 => Ok(&mut self.copy),
            _ => Err(refused(D2d1Case::NotObject)),
        }
    }
}

fn world(place: Place) -> World {
    let format = Format { code: 87, alpha: PREMULTIPLIED };
    let target = Target::new(9, place, ([1, 1], format), [DPI; 2]);
    let mut drawn = Image::new([1, 1], format).unwrap();
    drawn.put_row(sake_geom::Point { x: 0, y: 0 }, &[1, 2, 3, 4]);
    World { target, drawn, copy: Image::new([1, 1], format).unwrap() }
}

fn state<'a>(world: &'a mut World, memory: &'a mut BTreeMap<u32, u8>) -> Snapshot<'a> {
    Snapshot { objects: world, guest: Guest::sole(memory) }
}

fn nothing() -> Replied {
    Replied::Word(0)
}

const ARGS: (ComObject, Va, ComObject, Va) = (ComObject(3), Va::new(0), ComObject(1), Va::new(0));

#[test]
fn the_target_is_settled_then_copied() {
    let mut memory = BTreeMap::new();
    let mut world = world(Place::Bitmap(2));
    let asked = CopyFromRenderTarget::start(state(&mut world, &mut memory), ARGS).unwrap();
    let Step::Ask(Wanting::Settle(1), taking) = asked else { panic!("{asked:?}") };
    let done = CopyFromRenderTarget::resume(state(&mut world, &mut memory), taking, nothing());
    assert_eq!(done, Ok(Step::Done(Answer::new(0))));
    assert_eq!(world.copy, world.drawn);
}

#[test]
fn a_context_without_a_bitmap_asks_to_be_recreated() {
    let mut memory = BTreeMap::new();
    let mut world = world(Place::Context);
    let asked = CopyFromRenderTarget::start(state(&mut world, &mut memory), ARGS).unwrap();
    let Step::Ask(_, taking) = asked else { panic!("{asked:?}") };
    let done = CopyFromRenderTarget::resume(state(&mut world, &mut memory), taking, nothing());
    assert_eq!(done, Ok(Step::Done(Answer::new(RECREATE_TARGET))));
}

proptest! {
    #[test]
    fn a_remembered_error_is_answered_after_settling(tags in any::<[u32; 4]>()) {
        let mut memory = BTreeMap::new();
        let mut world = world(Place::Bitmap(2));
        world.target.scene.record(0x8899_0001, tags);
        let asked = CopyFromRenderTarget::start(state(&mut world, &mut memory), ARGS).unwrap();
        let Step::Ask(_, taking) = asked else { panic!("{asked:?}") };
        let done = CopyFromRenderTarget::resume(state(&mut world, &mut memory), taking, nothing());
        prop_assert_eq!(done, Ok(Step::Done(Answer::new(0x8899_0001))));
    }
}
