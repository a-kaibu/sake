//! 道の関数の性質: 作った道・足した図形が規則の答えと同じこと、引数の確かめの順、拒んだ呼び出しが何も変えないこと。形の規則は
//! `sake-gdiplus-rules` が確かめる。

use proptest::prelude::*;

use sake_gdiplus_rules::path::arc::Arc;

use super::*;
use crate::path::edit::{add_path_path, get_path_last_point, reverse_path};
use sake_winapi::args::{Coord, Extent};
use crate::testing::{BASE, Mapped, PLACES, fault};

const OUT: u32 = BASE;
const POINTS: u32 = BASE + 16;
const TYPES: u32 = BASE + 128;
const COPY: u32 = BASE + 160;

struct World {
    made: u32,
    paths: BTreeMap<u32, Path>,
    memory: Mapped,
}

impl World {
    fn new() -> Self {
        Self { made: 0, paths: BTreeMap::new(), memory: Mapped::new(&[7; PLACES]) }
    }

    fn state(&mut self, running: bool) -> State<'_> {
        State { running, made: &mut self.made, paths: &mut self.paths, guest: self.memory.guest() }
    }

    fn word(&self, at: u32) -> u32 {
        self.memory.read(at).unwrap_or(0xdead_beef)
    }

    fn new_path(&mut self, fill: u32) -> GpPath {
        assert_eq!(create_path(self.state(true), (EnumNumber(fill), Va::new(OUT))), Ok(status(Status::Ok)));
        GpPath(self.word(OUT))
    }

    fn path(&self, handle: GpPath) -> Path {
        self.paths.get(&handle.0).cloned().unwrap_or(Path::new(0xdead_beef))
    }
}

fn status(status: Status) -> Answer {
    Answer::new(status.code())
}

fn point_words() -> impl Strategy<Value = Vec<[u32; 2]>> {
    let word = prop_oneof![prop::sample::select(vec![0_u32, 1, 2, u32::MAX, 0x3f80_0000, 0x7fc0_0000]), any::<u32>()];
    prop::collection::vec([word.clone(), word], 1..=8)
}

fn real_points(words: &[[u32; 2]], real: fn(u32) -> Real) -> Vec<Point> {
    words.iter().map(|&[x, y]| Point { x: real(x), y: real(y) }).collect()
}

/// NaN も含めてビットで比べる。
fn bits(path: &Path) -> (u32, Vec<(u32, u32, u8)>) {
    (path.fill, path.nodes.iter().map(|node| (node.at.x.bits(), node.at.y.bits(), node.kind)).collect())
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn a_new_path_is_empty_and_keeps_the_fill_number(fill: u32, next: u32) {
        let mut world = World::new();
        prop_assert_eq!(create_path(world.state(false), (EnumNumber(fill), Va::new(OUT))), Ok(status(Status::NotInitialized)));
        prop_assert_eq!(create_path(world.state(true), (EnumNumber(fill), Va::new(0))), Ok(status(Status::InvalidParameter)));
        prop_assert_eq!(create_path(world.state(true), (EnumNumber(fill), Va::new(1))), Err(fault()));
        prop_assert!(world.paths.is_empty() && world.made == 0);
        let path = world.new_path(fill);
        prop_assert_eq!(world.path(path), Path::new(fill));
        prop_assert_eq!(get_path_fill_mode(world.state(true), (path, Va::new(OUT))), Ok(status(Status::Ok)));
        prop_assert_eq!(world.word(OUT), fill);
        prop_assert_eq!(set_path_fill_mode(world.state(true), (path, EnumNumber(next))), Ok(status(Status::Ok)));
        prop_assert_eq!(world.path(path).fill, next);
        prop_assert_eq!(set_path_fill_mode(world.state(true), (GpPath(0), EnumNumber(fill))), Ok(status(Status::InvalidParameter)));
        prop_assert_eq!(get_path_fill_mode(world.state(true), (path, Va::new(0))), Ok(status(Status::InvalidParameter)));
        prop_assert_eq!(world.path(path).fill, next);
    }

    #[test]
    fn a_listed_path_holds_what_the_rules_make(points in point_words(), types in prop::collection::vec(prop::sample::select(vec![0_u8, 1, 3, 0x81, 0x83, 2]), 8), fill in 0_u32..4, whole_points: bool) {
        type Create = fn(State<'_>, (Va, Va, DataLength, EnumNumber, Va)) -> Result<Answer, Halt>;
        let (create, real): (Create, fn(u32) -> Real) = if whole_points { (create_path2i, whole) } else { (create_path2, Real::from_bits) };
        let mut world = World::new();
        prop_assert!(world.memory.put_words(POINTS, &points.iter().flatten().copied().collect::<Vec<_>>()).is_some());
        prop_assert!(world.memory.put(TYPES, &types).is_some());
        let count = points.len();
        let length = DataLength(u32::try_from(count).unwrap_or(0));
        let made = create(world.state(true), (Va::new(POINTS), Va::new(TYPES), length, EnumNumber(fill), Va::new(OUT)));
        if fill > 1 {
            prop_assert_eq!(made, Ok(status(Status::OutOfMemory)));
            prop_assert_eq!(world.word(OUT), 0);
            prop_assert!(world.paths.is_empty());
        } else {
            prop_assert_eq!(made, Ok(status(Status::Ok)));
            let expected = Path::of(fill, &real_points(&points, real), types.get(..count).unwrap_or(&[]));
            prop_assert_eq!(bits(&world.path(GpPath(world.word(OUT)))), bits(&expected));
        }
    }

    #[test]
    fn a_listed_path_is_refused_in_order(running: bool, points: bool, types: bool, out: bool, count in prop::sample::select(vec![-1_i32, 0])) {
        type Create = fn(State<'_>, (Va, Va, DataLength, EnumNumber, Va)) -> Result<Answer, Halt>;
        let pick = |present: bool, at: u32| Va::new(if present { at } else { 0 });
        let creates: [(Create, bool); 2] = [(create_path2, false), (create_path2i, true)];
        for (create, integers) in creates {
            let mut world = World::new();
            let found = create(world.state(running), (pick(points, POINTS), pick(types, TYPES), DataLength(count.cast_unsigned()), EnumNumber(0), pick(out, OUT)));
            let expected = if !running {
                Status::NotInitialized
            } else if !(points && types && out) {
                Status::InvalidParameter
            } else {
                Status::OutOfMemory
            };
            prop_assert_eq!(found, Ok(status(expected)));
            prop_assert!(world.paths.is_empty());
            let cleared = expected == Status::OutOfMemory && !(integers && count < 0);
            prop_assert_eq!(world.word(OUT) == 0, cleared);
        }
    }

    #[test]
    fn a_shape_is_the_rules_shape(x in -5_i32..50, y in -5_i32..50, width in -2_i32..50, height in -2_i32..50) {
        type Real4 = fn(State<'_>, (GpPath, Real, Real, Real, Real)) -> Result<Answer, Halt>;
        type Int4 = fn(State<'_>, (GpPath, Coord, Coord, Extent, Extent)) -> Result<Answer, Halt>;
        type Add = fn(&mut Path, [Real; 4]) -> Status;
        let place = [x, y, width, height].map(Real::from_int);
        let [a, b, c, d] = place;
        let shapes: [(Real4, Int4, Add); 2] = [(add_path_ellipse, add_path_ellipse_i, Path::add_ellipse), (add_path_rectangle, add_path_rectangle_i, Path::add_rectangle)];
        for (real, integer, add) in shapes {
            let mut expected = Path::new(0);
            prop_assert_eq!(add(&mut expected, place), Status::Ok);
            let mut world = World::new();
            let (first, second) = (world.new_path(0), world.new_path(0));
            prop_assert_eq!(real(world.state(true), (first, a, b, c, d)), Ok(status(Status::Ok)));
            prop_assert_eq!(integer(world.state(true), (second, Coord(x), Coord(y), Extent(width), Extent(height))), Ok(status(Status::Ok)));
            prop_assert_eq!(bits(&world.path(first)), bits(&expected));
            prop_assert_eq!(bits(&world.path(second)), bits(&expected));
            prop_assert_eq!(real(world.state(true), (GpPath(0), a, b, c, d)), Ok(status(Status::InvalidParameter)));
            prop_assert_eq!(integer(world.state(true), (GpPath(0), Coord(x), Coord(y), Extent(width), Extent(height))), Ok(status(Status::InvalidParameter)));
        }
    }

    #[test]
    fn rectangles_are_added_one_by_one(rects in prop::collection::vec((0_u32..50, 0_u32..50, 0_u32..50, 0_u32..50), 1..4)) {
        let mut world = World::new();
        let path = world.new_path(0);
        let mut expected = Path::new(0);
        for (at, &(x, y, width, height)) in (0_u32..).zip(&rects) {
            let place = [x, y, width, height].map(|value| Real::from_int(value.cast_signed()));
            prop_assert_eq!(expected.add_rectangle(place), Status::Ok);
            for (index, value) in (0_u32..).zip([x, y, width, height]) {
                let place = Va::new(BASE.wrapping_add(at.wrapping_mul(16)).wrapping_add(index.wrapping_mul(4)));
                prop_assert_eq!(world.memory.guest().write(place, &value.to_le_bytes()), Ok(()));
            }
        }
        let count = DataLength(u32::try_from(rects.len()).map_err(|_| TestCaseError::fail("多すぎる"))?);
        let rects = Va::new(BASE);
        prop_assert_eq!(add_path_rectangles_i(world.state(true), (path, rects, count)), Ok(status(Status::Ok)));
        prop_assert_eq!(bits(&world.path(path)), bits(&expected));
        prop_assert_eq!(add_path_rectangles(world.state(true), (path, rects, DataLength(0))), Ok(status(Status::InvalidParameter)));
    }

    #[test]
    fn a_polygon_is_the_rules_polygon(points in point_words(), whole_points: bool) {
        type Add = fn(State<'_>, (GpPath, Va, DataLength)) -> Result<Answer, Halt>;
        let (add, real): (Add, fn(u32) -> Real) = if whole_points { (add_path_polygon_i, whole) } else { (add_path_polygon, Real::from_bits) };
        let mut world = World::new();
        let path = world.new_path(0);
        prop_assert!(world.memory.put_words(POINTS, &points.iter().flatten().copied().collect::<Vec<_>>()).is_some());
        let length = DataLength(u32::try_from(points.len()).unwrap_or(0));
        let mut expected = Path::new(0);
        let status_of_rules = expected.add_polygon(&real_points(&points, real));
        prop_assert_eq!(add(world.state(true), (path, Va::new(POINTS), length)), Ok(status(status_of_rules)));
        prop_assert_eq!(bits(&world.path(path)), bits(&expected));
        prop_assert_eq!(add(world.state(true), (GpPath(0), Va::new(POINTS), length)), Ok(status(Status::InvalidParameter)));
        let unreadable = add(world.state(true), (path, Va::new(1), DataLength(3)));
        prop_assert_eq!(unreadable, Err(fault()));
        prop_assert_eq!(bits(&world.path(path)), bits(&expected));
        // 数が負と点が NULL の扱いは、整数の関数だけが違う。
        let negative = if whole_points { Status::OutOfMemory } else { Status::InvalidParameter };
        prop_assert_eq!(add(world.state(true), (path, Va::new(POINTS), DataLength(u32::MAX))), Ok(status(negative)));
        let null = add(world.state(true), (path, Va::new(0), DataLength(3)));
        prop_assert_eq!(null, if whole_points { Err(fault()) } else { Ok(status(Status::InvalidParameter)) });
    }

    #[test]
    fn the_points_and_types_are_copied_out(points in point_words(), room in -2_i32..12) {
        let mut world = World::new();
        let path = world.new_path(1);
        let nodes: Vec<Node> = real_points(&points, Real::from_bits).into_iter().map(|at| Node { at, kind: 1 }).collect();
        let count = nodes.len();
        if let Some(held) = world.paths.get_mut(&path.0) {
            held.nodes = nodes;
        }
        prop_assert_eq!(get_point_count(world.state(true), (path, Va::new(OUT))), Ok(status(Status::Ok)));
        prop_assert_eq!(usize::try_from(world.word(OUT)).ok(), Some(count));
        let fits = usize::try_from(room).ok().filter(|room| *room > 0);
        let expected = match fits {
            None => Status::InvalidParameter,
            Some(room) if room < count => Status::InsufficientBuffer,
            Some(_) => Status::Ok,
        };
        let length = DataLength(room.cast_unsigned());
        prop_assert_eq!(get_path_points(world.state(true), (path, Va::new(COPY), length)), Ok(status(expected)));
        let first = if expected == Status::Ok { points.first().map(|[x, _]| Real::from_bits(*x).bits()) } else { Some(0x0707_0707) };
        prop_assert_eq!(Some(world.word(COPY)), first);
        prop_assert_eq!(get_path_types(world.state(true), (path, Va::new(TYPES), length)), Ok(status(expected)));
        let kind = if expected == Status::Ok { 1 } else { 7 };
        prop_assert_eq!(world.word(TYPES).to_le_bytes().first().copied(), Some(kind));
        prop_assert_eq!(get_path_points(world.state(true), (path, Va::new(0), length)), Ok(status(Status::InvalidParameter)));
        prop_assert_eq!(get_path_types(world.state(true), (GpPath(0), Va::new(TYPES), length)), Ok(status(Status::InvalidParameter)));
        prop_assert_eq!(get_point_count(world.state(true), (path, Va::new(0))), Ok(status(Status::InvalidParameter)));
    }

    #[test]
    fn a_clone_is_a_new_equal_path(points in point_words(), fill: u32) {
        let mut world = World::new();
        let path = world.new_path(fill);
        if let Some(held) = world.paths.get_mut(&path.0) {
            held.nodes = real_points(&points, Real::from_bits).into_iter().map(|at| Node { at, kind: 1 }).collect();
        }
        prop_assert_eq!(clone_path(world.state(true), (path, Va::new(OUT))), Ok(status(Status::Ok)));
        let copy = GpPath(world.word(OUT));
        prop_assert_ne!(copy.0, path.0);
        prop_assert_eq!(bits(&world.path(copy)), bits(&world.path(path)));
        prop_assert_eq!(clone_path(world.state(true), (GpPath(0), Va::new(OUT))), Ok(status(Status::InvalidParameter)));
        prop_assert_eq!(clone_path(world.state(true), (path, Va::new(0))), Ok(status(Status::InvalidParameter)));
        prop_assert_eq!(world.paths.len(), 2);
    }

    #[test]
    fn reset_and_delete_change_only_their_path(fill: u32, other: u32) {
        let mut world = World::new();
        let (path, kept) = (world.new_path(fill), world.new_path(other));
        prop_assert_eq!(add_path_rectangle(world.state(true), (path, Real::ZERO, Real::ZERO, Real::ONE, Real::ONE)), Ok(status(Status::Ok)));
        prop_assert_eq!(reset_path(world.state(true), (path,)), Ok(status(Status::Ok)));
        prop_assert_eq!(world.path(path), Path::new(0));
        prop_assert_eq!(reset_path(world.state(true), (GpPath(0),)), Ok(status(Status::InvalidParameter)));
        prop_assert_eq!(delete_path(world.state(true), (GpPath(0),)), Ok(status(Status::InvalidParameter)));
        prop_assert_eq!(delete_path(world.state(true), (path,)), Ok(status(Status::Ok)));
        prop_assert_eq!(delete_path(world.state(true), (path,)), Err(Halt::Refused(GdiplusCase::UnknownObject.into())));
        prop_assert_eq!(world.path(kept), Path::new(other));
        prop_assert_eq!(world.paths.len(), 1);
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(200))]

    #[test]
    fn building_calls_change_the_path_as_the_rules_do(at in prop::collection::vec(any::<i16>(), 8), fresh: bool) {
        let value: Vec<Real> = at.iter().map(|&word| Real::from_int(i32::from(word))).collect();
        let [x1, y1, x2, y2, x3, y3, x4, y4] = <[Real; 8]>::try_from(value).unwrap();
        let points = [[x1, y1], [x2, y2], [x3, y3], [x4, y4]].map(|[x, y]| Point { x, y });
        let mut world = World::new();
        let path = world.new_path(0);
        let mut expected = Path::new(0);
        if fresh {
            prop_assert_eq!(start_path_figure(world.state(true), (path,)), Ok(status(Status::Ok)));
            expected.start_figure();
        }
        prop_assert_eq!(add_path_line(world.state(true), (path, x1, y1, x2, y2)), Ok(status(expected.add_lines(&points[..2]))));
        prop_assert_eq!(close_path_figure(world.state(true), (path,)), Ok(status(Status::Ok)));
        expected.close_figure();
        prop_assert_eq!(add_path_bezier(world.state(true), (path, x1, y1, x2, y2, x3, y3, x4, y4)), Ok(status(expected.add_beziers(&points))));
        prop_assert_eq!(close_path_figures(world.state(true), (path,)), Ok(status(Status::Ok)));
        expected.close_figures();
        prop_assert_eq!(world.path(path), expected);
    }

    #[test]
    fn arc_calls_change_the_path_as_the_rules_do(x in -50i32..50, y in -50i32..50, width in -2i32..50, height in -2i32..50, start in -720i32..720, sweep in -720i32..720) {
        let [a, b, c, d, from, turn] = [x, y, width, height, start, sweep].map(Real::from_int);
        let arc = Arc { rect: [a, b, c, d], start: from, sweep: turn };
        let mut world = World::new();
        let path = world.new_path(0);
        let mut expected = Path::new(0);
        prop_assert_eq!(add_path_arc(world.state(true), (path, a, b, c, d, from, turn)), Ok(status(expected.add_arc(&arc))));
        prop_assert_eq!(add_path_pie(world.state(true), (path, a, b, c, d, from, turn)), Ok(status(expected.add_pie(&arc))));
        prop_assert_eq!(add_path_arc_i(world.state(true), (path, Coord(x), Coord(y), Extent(width), Extent(height), from, turn)), Ok(status(expected.add_arc(&arc))));
        prop_assert_eq!(add_path_pie_i(world.state(true), (path, Coord(x), Coord(y), Extent(width), Extent(height), from, turn)), Ok(status(expected.add_pie(&arc))));
        prop_assert_eq!(bits(&world.path(path)), bits(&expected));
    }

    #[test]
    fn a_path_is_reversed_added_and_asked(x in -20_i32..20, y in -20_i32..20) {
        let mut world = World::new();
        let (path, added) = (world.new_path(0), world.new_path(0));
        let at = Va::new(OUT);
        prop_assert_eq!(get_path_last_point(world.state(true), (path, at)), Ok(status(Status::InvalidParameter)));
        prop_assert_eq!(add_path_path(world.state(true), (path, added, EnumNumber(0))), Ok(status(Status::InvalidParameter)));
        let line = (added, Coord(x), Coord(y), Coord(x.wrapping_add(1)), Coord(y));
        prop_assert_eq!(add_path_line_i(world.state(true), line), Ok(status(Status::Ok)));
        prop_assert_eq!(add_path_path(world.state(true), (path, added, EnumNumber(1))), Ok(status(Status::Ok)));
        prop_assert_eq!(world.path(path).nodes, world.path(added).nodes);
        prop_assert_eq!(reverse_path(world.state(true), (path,)), Ok(status(Status::Ok)));
        prop_assert_eq!(get_path_last_point(world.state(true), (path, at)), Ok(status(Status::Ok)));
        prop_assert_eq!(world.word(OUT), Real::from_int(x).bits());
        prop_assert_eq!(get_path_last_point(world.state(true), (path, Va::new(0))), Ok(status(Status::InvalidParameter)));
        prop_assert_eq!(reverse_path(world.state(true), (GpPath(0),)), Ok(status(Status::InvalidParameter)));
    }
}
