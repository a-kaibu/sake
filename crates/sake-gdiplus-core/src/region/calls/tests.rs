//! 領域の関数の性質。境と空かどうかの規則は `sake-gdiplus-rules` が確かめる。

use sake_gdiplus_rules::arithmetic::Arithmetic;
use sake_winapi::portable::HandleOut;
use proptest::prelude::*;

use super::*;
use sake_gdiplus_rules::graphics::Target;
use sake_gdiplus_rules::matrix::{Matrix, Order};
use crate::testing::{BASE, Mapped, PLACES, fault};

const GRAPHICS: GpGraphics = GpGraphics(4001);
const OUT: u32 = BASE;
const RECT: u32 = BASE + 32;
const COPY: u32 = BASE + 64;

struct World {
    made: u32,
    regions: BTreeMap<u32, Region>,
    graphics: BTreeMap<u32, Graphics>,
    memory: Mapped,
}

impl World {
    fn new() -> Self {
        let graphics = BTreeMap::from([(GRAPHICS.0, Graphics::on(Target::Image(1)))]);
        Self { made: 0, regions: BTreeMap::new(), graphics, memory: Mapped::new(&[7; PLACES]) }
    }

    fn state(&mut self, running: bool) -> State<'_> {
        State { running, made: &mut self.made, regions: &mut self.regions, graphics: &self.graphics, guest: self.memory.guest(), arithmetic: Arithmetic::Nearest }
    }

    fn handle(&self) -> GpRegion {
        GpRegion(self.memory.read(OUT).unwrap_or(0))
    }
}

fn status(status: Status) -> Answer {
    Answer::new(status.code())
}

fn unknown() -> Halt {
    Halt::Refused(GdiplusCase::UnknownObject.into())
}

fn words4() -> impl Strategy<Value = [i32; 4]> {
    prop::array::uniform4(-50_i32..50)
}

type Create = fn(State<'_>, (Va, HandleOut)) -> Result<Answer, Halt>;
type Query = fn(State<'_>, (GpRegion, GpGraphics, Va)) -> Result<Answer, Halt>;

const QUERIES: [Query; 3] = [is_empty_region, get_region_bounds, get_region_bounds_i];

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn a_region_is_made_and_deleted(values in words4(), integers: bool) {
        let (create, word): (Create, fn(i32) -> u32) = if integers {
            (create_region_rect_i, |value| value.cast_unsigned())
        } else {
            (create_region_rect, |value| Real::from_int(value).bits())
        };
        let mut world = World::new();
        prop_assert!(world.memory.put_words(RECT, &values.map(word)).is_some());
        for (rect, out) in [(0, OUT), (RECT, 0)] {
            prop_assert_eq!(create(world.state(false), (Va::new(rect), HandleOut::narrow(Va::new(out)))), Ok(status(Status::NotInitialized)));
            prop_assert_eq!(create(world.state(true), (Va::new(rect), HandleOut::narrow(Va::new(out)))), Ok(status(Status::InvalidParameter)));
        }
        prop_assert_eq!(create(world.state(true), (Va::new(1), HandleOut::narrow(Va::new(OUT)))), Err(fault()));
        prop_assert!(world.regions.is_empty() && world.made == 0);
        prop_assert_eq!(create(world.state(true), (Va::new(RECT), HandleOut::narrow(Va::new(OUT)))), Ok(status(Status::Ok)));
        let rect = world.handle();
        prop_assert_eq!(world.regions.get(&rect.0), Some(&Region::Rect(values.map(Real::from_int))));

        prop_assert_eq!(create_region(world.state(false), (HandleOut::narrow(Va::new(OUT)),)), Ok(status(Status::NotInitialized)));
        prop_assert_eq!(create_region(world.state(true), (HandleOut::narrow(Va::new(0)),)), Ok(status(Status::InvalidParameter)));
        prop_assert_eq!(create_region(world.state(true), (HandleOut::narrow(Va::new(OUT)),)), Ok(status(Status::Ok)));
        let everything = world.handle();
        prop_assert_eq!(world.regions.get(&everything.0), Some(&Region::Everything));

        prop_assert_eq!(delete_region(world.state(true), (GpRegion(0),)), Ok(status(Status::InvalidParameter)));
        prop_assert_eq!(delete_region(world.state(true), (rect,)), Ok(status(Status::Ok)));
        prop_assert_eq!(delete_region(world.state(true), (rect,)), Err(unknown()));
        prop_assert_eq!(world.regions.len(), 1);
    }

    #[test]
    fn queries_answer_from_the_region(rects in prop::collection::vec(words4(), 0..4), shift in 1_i32..5) {
        let mut world = World::new();
        let region = Region::Rects(rects.iter().map(|rect| rect.map(Real::from_int)).collect());
        world.regions.insert(5, region.clone());
        let held = GpRegion(5);
        for query in QUERIES {
            prop_assert_eq!(query(world.state(true), (held, GRAPHICS, Va::new(0))), Ok(status(Status::InvalidParameter)));
            prop_assert_eq!(query(world.state(true), (GpRegion(0), GRAPHICS, Va::new(COPY))), Ok(status(Status::InvalidParameter)));
            prop_assert_eq!(query(world.state(true), (held, GpGraphics(0), Va::new(COPY))), Ok(status(Status::InvalidParameter)));
            prop_assert_eq!(query(world.state(true), (GpRegion(6), GRAPHICS, Va::new(COPY))), Err(unknown()));
            prop_assert_eq!(query(world.state(true), (held, GpGraphics(6), Va::new(COPY))), Err(unknown()));
            prop_assert_eq!(query(world.state(true), (held, GRAPHICS, Va::new(1))), Err(fault()));
        }
        prop_assert_eq!(world.memory.read(COPY), Some(0x0707_0707));

        let page = Graphics::on(Target::Image(1)).page;
        prop_assert_eq!(is_empty_region(world.state(true), (held, GRAPHICS, Va::new(COPY))), Ok(status(Status::Ok)));
        prop_assert_eq!(world.memory.read(COPY), Some(u32::from(region.is_empty(page))));
        let bounds: [(Query, fn(Real) -> u32); 2] = [(get_region_bounds, Real::bits), (get_region_bounds_i, Real::to_int)];
        for (query, word) in bounds {
            prop_assert_eq!(query(world.state(true), (held, GRAPHICS, Va::new(COPY))), Ok(status(Status::Ok)));
            let found = [0, 4, 8, 12].map(|at| world.memory.read(COPY.saturating_add(at)));
            prop_assert_eq!(found, region.bounds().map(|value| Some(word(value))));
        }

        if let Some(graphics) = world.graphics.get_mut(&GRAPHICS.0) {
            graphics.world = Matrix::IDENTITY.translated(Real::from_int(shift), Real::ZERO, Order::Prepend);
        }
        for query in QUERIES {
            prop_assert_eq!(query(world.state(true), (held, GRAPHICS, Va::new(COPY))), Err(Halt::Refused(GdiplusCase::TransformedDrawing.into())));
        }
    }

    #[test]
    fn a_region_is_emptied_and_made_infinite(rect in words4()) {
        let mut world = World::new();
        world.regions.insert(5, Region::Rect(rect.map(Real::from_int)));
        prop_assert_eq!(set_empty(world.state(true), (GpRegion(5),)), Ok(status(Status::Ok)));
        prop_assert_eq!(world.regions.get(&5), Some(&Region::Rects(Vec::new())));
        prop_assert_eq!(set_infinite(world.state(true), (GpRegion(5),)), Ok(status(Status::Ok)));
        prop_assert_eq!(world.regions.get(&5), Some(&Region::Everything));
        prop_assert_eq!(set_empty(world.state(true), (GpRegion(0),)), Ok(status(Status::InvalidParameter)));
        prop_assert_eq!(set_infinite(world.state(true), (GpRegion(6),)), Err(unknown()));
    }
}
