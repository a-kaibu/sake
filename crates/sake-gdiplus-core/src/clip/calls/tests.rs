//! 切り抜きの関数の性質。限りの無い切り抜きから始め、長方形を合わせ、ずらし、戻すと、範囲は規則の切り抜きと同じになる。

use sake_gdiplus_rules::arithmetic::Arithmetic;
use proptest::prelude::*;
use sake_gdiplus_rules::graphics::Target;
use sake_gdiplus_rules::matrix::Matrix;

use super::*;
use sake_winapi::args::{GpPath, GpRegion};
use crate::testing::{BASE, Mapped, PLACES};
use crate::clip::copy;
use sake_gdi32_core::dc::Hgdi;
use sake_gdi32_core::regions::Regions;
use sake_gdiplus_rules::region::Region;
use sake_raster::gdi::region::{Area as Pixels, Held};
use sake_winapi::args::Hrgn;

fn status(status: Status) -> Answer {
    Answer::new(status.code())
}

struct World {
    graphics: BTreeMap<u32, Graphics>,
    paths: BTreeMap<u32, sake_gdiplus_rules::path::Path>,
    regions: BTreeMap<u32, sake_gdiplus_rules::region::Region>,
    memory: Mapped,
}

impl World {
    fn state(&mut self) -> State<'_> {
        State { graphics: &mut self.graphics, paths: &self.paths, regions: &self.regions, guest: self.memory.guest() }
    }

    /// 描く先 1 の切り抜き。
    fn clip(&self) -> Option<&Area> {
        self.graphics.get(&1).map(|held| &held.clip)
    }
}

/// 領域を一つ持つ GDI の表。
struct OneRegion(Held);

impl Regions for OneRegion {
    fn region(&self, handle: Hgdi) -> Option<&Held> {
        (handle.0 == 7).then_some(&self.0)
    }

    fn region_mut(&mut self, handle: Hgdi) -> Option<&mut Held> {
        (handle.0 == 7).then_some(&mut self.0)
    }

    fn add_region(&mut self, _: Held) -> Option<Hgdi> {
        None
    }
}

/// 描く先 1 の切り抜きの範囲を読み、`expected` と比べる。
fn check(world: &mut World, expected: &Area) -> Result<(), TestCaseError> {
    prop_assert_eq!(world.clip(), Some(expected));
    let settings = world.graphics.get(&1).map(Graphics::settings);
    let Some(settings) = settings else { return Ok(()) };
    let graphics = GpGraphics(1);
    prop_assert_eq!(get_clip_bounds(world.state(), (graphics, Va::new(BASE))), Ok(status(Status::Ok)));
    let bounds = bounds_of(expected.bounds(), &settings.placing(), settings.page.dots());
    for (at, value) in (0_u32..).zip(bounds.into_iter().flatten()) {
        prop_assert_eq!(world.memory.read(BASE.wrapping_add(at.wrapping_mul(4))), Some(value.bits()));
    }
    prop_assert_eq!(is_clip_empty(world.state(), (graphics, Va::new(BASE))), Ok(status(Status::Ok)));
    prop_assert_eq!(world.memory.read(BASE), Some(u32::from(expected.bounds().is_none())));
    Ok(())
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn a_clip_copies_to_regions_and_other_graphics(left in -30_i64..30, top in -30_i64..30, width in 0_i64..30, height in 0_i64..30, mode in 0_u32..8) {
        let mut graphics = BTreeMap::from([(1, Graphics::on(Target::Image(1))), (2, Graphics::on(Target::Image(1)))]);
        let mut regions = BTreeMap::from([(3, Region::Everything)]);
        let gdi = OneRegion(Held::from(sake_raster::gdi::region::Region::rect(Pixels { left, top, right: left.saturating_add(width), bottom: top.saturating_add(height) })));
        macro_rules! state {
            () => {
                copy::State { graphics: &mut graphics, regions: &mut regions, gdi: &gdi }
            };
        }
        let (first, second) = (GpGraphics(1), GpGraphics(2));
        let answered = copy::set_clip_hrgn(state!(), (first, Hrgn(7), EnumNumber(mode)));
        prop_assert_eq!(answered, Ok(status(if mode < 6 { Status::Ok } else { Status::InvalidParameter })));
        prop_assert_eq!(copy::set_clip_graphics(state!(), (second, first, EnumNumber(0))), Ok(status(Status::Ok)));
        prop_assert_eq!(graphics.get(&1).map(|held| held.clip.bounds()), graphics.get(&2).map(|held| held.clip.bounds()));
        prop_assert_eq!(copy::set_clip_graphics(state!(), (first, first, EnumNumber(0))), Ok(status(Status::ObjectBusy)));
        prop_assert_eq!(copy::get_clip(state!(), (first, GpRegion(3))), Ok(status(Status::Ok)));
        let everything = graphics.get(&1).is_some_and(|held| held.clip.is_everything());
        prop_assert_eq!(matches!(regions.get(&3), Some(Region::Everything)), everything);
    }

    #[test]
    fn a_rectangle_region_clips_like_a_rectangle(x in 0_i32..30, y in 0_i32..30, width in 0_i32..30, height in 0_i32..30, mode in 0_u32..6) {
        let rect = [x, y, width, height].map(Real::from_int);
        let graphics = GpGraphics(1);
        let region = sake_gdiplus_rules::region::Region::Rects(vec![rect]);
        let mut world = World { graphics: BTreeMap::from([(1, Graphics::on(Target::Image(1)))]), paths: BTreeMap::new(), regions: BTreeMap::from([(3, region)]), memory: Mapped::new(&[0; PLACES]) };
        let held = |world: &World| world.graphics.get(&1).map(|found| found.clip.bounds());
        prop_assert_eq!(set_clip_region(world.state(), (graphics, GpRegion(3), EnumNumber(mode))), Ok(status(Status::Ok)));
        let by_region = held(&world);
        prop_assert_eq!(reset_clip(world.state(), (graphics,)), Ok(status(Status::Ok)));
        prop_assert_eq!(set_clip_rect(world.state(), (graphics, rect[0], rect[1], rect[2], rect[3], EnumNumber(mode))), Ok(status(Status::Ok)));
        prop_assert_eq!(by_region, held(&world));
    }

    #[test]
    fn a_rectangle_path_clips_like_a_rectangle(x in 0_i32..30, y in 0_i32..30, width in 1_i32..30, height in 1_i32..30, mode in 0_u32..6) {
        let mut world = World { graphics: BTreeMap::from([(1, Graphics::on(Target::Image(1)))]), paths: BTreeMap::new(), regions: BTreeMap::new(), memory: Mapped::new(&[0; PLACES]) };
        let graphics = GpGraphics(1);
        let mut path = sake_gdiplus_rules::path::Path::new(0);
        prop_assert_eq!(path.add_rectangle([x, y, width, height].map(Real::from_int), Arithmetic::Nearest), Status::Ok);
        world.paths.insert(2, path);
        let held = |world: &World| world.graphics.get(&1).map(|found| found.clip.bounds());
        prop_assert_eq!(set_clip_path(world.state(), (graphics, GpPath(2), EnumNumber(mode))), Ok(status(Status::Ok)));
        let by_path = held(&world);
        prop_assert_eq!(reset_clip(world.state(), (graphics,)), Ok(status(Status::Ok)));
        prop_assert_eq!(set_clip_rect_i(world.state(), (graphics, Coord(x), Coord(y), Extent(width), Extent(height), EnumNumber(mode))), Ok(status(Status::Ok)));
        prop_assert_eq!(by_path, held(&world));
    }

    #[test]
    fn a_clip_is_set_moved_and_told(rects in prop::collection::vec((-50_i32..50, -50_i32..50, 0_i32..50, 0_i32..50, 0_u32..8), 0..4), dx in -20_i16..20, dy in -20_i16..20) {
        let mut world = World { graphics: BTreeMap::from([(1, Graphics::on(Target::Image(1)))]), paths: BTreeMap::new(), regions: BTreeMap::new(), memory: Mapped::new(&[0; PLACES]) };
        let graphics = GpGraphics(1);
        let mut expected = Area::everything();
        check(&mut world, &expected)?;
        for (index, (x, y, width, height, mode)) in (0_u32..).zip(rects) {
            let answered = if index % 2 == 0 {
                set_clip_rect_i(world.state(), (graphics, Coord(x), Coord(y), Extent(width), Extent(height), EnumNumber(mode)))
            } else {
                let [x, y, width, height] = [x, y, width, height].map(Real::from_int);
                set_clip_rect(world.state(), (graphics, x, y, width, height, EnumNumber(mode)))
            };
            let settings = world.graphics.get(&1).map(Graphics::settings);
            let how = Combine::of(mode);
            let block = settings.as_ref().and_then(|settings| placed([x, y, width, height].map(Real::from_int), &settings.placing(), settings.page.dots()));
            match (how, block) {
                (None, _) => prop_assert_eq!(answered, Ok(status(Status::InvalidParameter))),
                (Some(how), Some(block)) => {
                    prop_assert_eq!(answered, Ok(status(Status::Ok)));
                    expected = expected.combined(&Area::of(block), how);
                }
                (Some(_), None) => prop_assert_eq!(answered, Err(Halt::Refused(GdiplusCase::UnmeasuredClip.into()))),
            }
            check(&mut world, &expected)?;
        }
        let (dx, dy) = (Real::from_int(i32::from(dx)), Real::from_int(i32::from(dy)));
        prop_assert_eq!(translate_clip(world.state(), (graphics, dx, dy)), Ok(status(Status::Ok)));
        let settings = world.graphics.get(&1).map(Graphics::settings);
        if let Some(settings) = settings {
            let step = PerUnit(settings.page.dots()).step(&settings.placing(), Point { x: dx, y: dy });
            expected = expected.moved(step.x, step.y);
        }
        check(&mut world, &expected)?;
        prop_assert_eq!(reset_clip(world.state(), (graphics,)), Ok(status(Status::Ok)));
        check(&mut world, &Area::everything())?;
        for skew in [[1, 1, 0, 1], [1, 0, 1, 1]] {
            let [m11, m12, m21, m22] = skew.map(Real::from_int);
            if let Some(held) = world.graphics.get_mut(&1) {
                held.world = Matrix::of([m11, m12, m21, m22, Real::ZERO, Real::ZERO]);
            }
            prop_assert_eq!(translate_clip(world.state(), (graphics, dx, dy)), Err(Halt::Refused(GdiplusCase::UnmeasuredClip.into())));
        }
        prop_assert_eq!(reset_clip(world.state(), (GpGraphics(0),)), Ok(status(Status::InvalidParameter)));
        prop_assert_eq!(get_clip_bounds(world.state(), (graphics, Va::new(0))), Ok(status(Status::InvalidParameter)));
        prop_assert_eq!(is_clip_empty(world.state(), (GpGraphics(2), Va::new(BASE))), Err(Halt::Refused(GdiplusCase::UnknownObject.into())));
    }
}
