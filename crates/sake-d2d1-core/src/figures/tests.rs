use sake_vector::figure::{Figure as Shape, Outline};
use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_vector::stroke::Transformed;

use super::*;
use crate::tests::{put, words};

/// 番地 1 は長方形、2 は角の丸い長方形、3 は楕円、4 は集まり、5 は変換した図形、6 は線の書式、7 は描画の状態。
struct Held {
    rectangle: [Real; 4],
    rounded: [Real; 6],
    sources: Vec<u32>,
    matrix: [Real; 6],
    stroke: Stroke,
    block: Block,
    added: Vec<u32>,
}

impl References for Held {
    fn add_ref(&mut self, at: u32) -> Result<u32, Halt> {
        self.added.push(at);
        Ok(1)
    }
}

impl Objects for Held {
    fn figure(&self, at: u32) -> Option<Figure<'_>> {
        match at {
            1 => Some(Figure::Rectangle(&self.rectangle)),
            2 => Some(Figure::Rounded(&self.rounded)),
            3 => Some(Figure::Ellipse(&self.rectangle)),
            4 => Some(Figure::Group(1, &self.sources)),
            5 => Some(Figure::Transformed(1, &self.matrix)),
            6 => Some(Figure::Stroke(&self.stroke)),
            _ => None,
        }
    }

    fn shape(&self, at: u32) -> Result<Option<Shape>, D2d1Case> {
        match at {
            1 => Ok(Some(Shape::of(Outline::rectangle([self.rectangle[0], self.rectangle[1], self.rectangle[2], self.rectangle[3]])))),
            2 => Ok(None),
            _ => Err(D2d1Case::NotObject),
        }
    }

    fn block(&mut self, at: u32) -> Option<&mut Block> {
        (at == 7).then_some(&mut self.block)
    }
}

struct World {
    held: Held,
    memory: BTreeMap<u32, u8>,
}

fn world(bits: [u32; 6], dashes: Vec<u32>) -> World {
    let reals = bits.map(Real::from_bits);
    let [a, b, c, d, _, _] = reals;
    let stroke = Stroke { start: 1, end: 2, dash: 3, join: 4, miter: a, style: 5, offset: b, dashes, transform: Transformed::Fixed };
    let held = Held { rectangle: [a, b, c, d], rounded: reals, sources: vec![1, 2], matrix: reals, stroke, block: Block::of([0; 12]), added: Vec::new() };
    World { held, memory: (0x100..0x180).map(|at| (at, 0xEE)).collect() }
}

impl World {
    fn figures(&mut self) -> Figures<'_> {
        Figures { objects: &mut self.held, guest: Guest::sole(&mut self.memory) }
    }
}

proptest! {
    #[test]
    fn values_are_answered(bits in any::<[u32; 6]>()) {
        let mut world = world(bits, Vec::new());
        let out = Va::new(0x100);
        let done = Ok(Answer::new(0));
        prop_assert_eq!(get_rect(world.figures(), (ComObject(1), out)), done);
        prop_assert_eq!(words(&mut world.memory, 0x100, 4), bits[..4].to_vec());
        prop_assert_eq!(get_rounded_rect(world.figures(), (ComObject(2), out)), done);
        prop_assert_eq!(words(&mut world.memory, 0x100, 6), bits.to_vec());
        prop_assert_eq!(get_ellipse(world.figures(), (ComObject(3), out)), done);
        prop_assert_eq!(get_transform(world.figures(), (ComObject(5), out)), done);
        prop_assert_eq!(words(&mut world.memory, 0x100, 6), bits.to_vec());
        prop_assert_eq!(get_fill_mode(world.figures(), (ComObject(4),)), Ok(Answer::new(1)));
        prop_assert_eq!(get_source_geometry_count(world.figures(), (ComObject(4),)), Ok(Answer::new(2)));
        prop_assert!(get_rect(world.figures(), (ComObject(2), out)).is_err());
        prop_assert!(get_rounded_rect(world.figures(), (ComObject(1), out)).is_err());
        prop_assert!(get_ellipse(world.figures(), (ComObject(1), out)).is_err());
        prop_assert!(get_transform(world.figures(), (ComObject(1), out)).is_err());
        prop_assert!(get_fill_mode(world.figures(), (ComObject(1),)).is_err());
        prop_assert!(get_rect(world.figures(), (ComObject(1), Va::new(0))).is_err());
    }

    #[test]
    fn sources_are_handed(count in 0u32..5) {
        let mut world = world([0; 6], Vec::new());
        prop_assert_eq!(get_source_geometry(world.figures(), (ComObject(5), Va::new(0x100))), Ok(Answer::new(0)));
        prop_assert_eq!(words(&mut world.memory, 0x100, 1), vec![1]);
        world.held.added.clear();
        prop_assert_eq!(get_source_geometries(world.figures(), (ComObject(4), Va::new(0x140), DataLength(count))), Ok(Answer::new(0)));
        let expected: Vec<u32> = [1, 2, 0, 0, 0].into_iter().zip(0..count).map(|(source, _)| source).collect();
        prop_assert_eq!(words(&mut world.memory, 0x140, count), expected.clone());
        prop_assert_eq!(&world.held.added, &expected.into_iter().filter(|source| *source != 0).collect::<Vec<u32>>());
        prop_assert!(get_source_geometry(world.figures(), (ComObject(4), Va::new(0x100))).is_err());
    }

    #[test]
    fn styles_are_answered(bits in any::<[u32; 6]>(), dashes in prop::collection::vec(any::<u32>(), 0..4), count in 0u32..6) {
        let mut world = world(bits, dashes.clone());
        let this = (ComObject(6),);
        let [miter, offset, ..] = bits;
        prop_assert_eq!(get_start_cap(world.figures(), this), Ok(Answer::new(1)));
        prop_assert_eq!(get_end_cap(world.figures(), this), Ok(Answer::new(2)));
        prop_assert_eq!(get_dash_cap(world.figures(), this), Ok(Answer::new(3)));
        prop_assert_eq!(get_line_join(world.figures(), this), Ok(Answer::new(4)));
        prop_assert_eq!(get_dash_style(world.figures(), this), Ok(Answer::new(5)));
        prop_assert_eq!(get_transform_type(world.figures(), this), Ok(Answer::new(Transformed::Fixed.number())));
        prop_assert_eq!(get_miter_limit(world.figures(), this), Ok(Answer::single(miter)));
        prop_assert_eq!(get_dash_offset(world.figures(), this), Ok(Answer::single(offset)));
        prop_assert_eq!(get_dashes_count(world.figures(), this), Ok(Answer::new(u32::try_from(dashes.len()).unwrap())));
        prop_assert_eq!(get_dashes(world.figures(), (ComObject(6), Va::new(0x100), DataLength(count))), Ok(Answer::new(0)));
        let expected: Vec<u32> = dashes.into_iter().chain(core::iter::repeat(0)).zip(0..count).map(|(dash, _)| dash).collect();
        prop_assert_eq!(words(&mut world.memory, 0x100, count), expected);
        prop_assert!(get_start_cap(world.figures(), (ComObject(1),)).is_err());
    }

    #[test]
    fn descriptions_round_trip(state in any::<[u32; 12]>()) {
        let mut world = world([0; 6], Vec::new());
        put(&mut world.memory, 0x100, &state);
        prop_assert_eq!(set_description(world.figures(), (ComObject(7), Va::new(0x100))), Ok(Answer::new(0)));
        prop_assert_eq!(get_description(world.figures(), (ComObject(7), Va::new(0x140))), Ok(Answer::new(0)));
        prop_assert_eq!(words(&mut world.memory, 0x140, 12), state.to_vec());
        prop_assert!(get_description(world.figures(), (ComObject(1), Va::new(0x140))).is_err());
        prop_assert!(set_description(world.figures(), (ComObject(7), Va::new(0))).is_err());
    }
}

proptest! {
    /// 記述 1 の 14 語は全て残り、記述 0 の書き込みは混ぜ方と単位を変えない。
    #[test]
    fn descriptions1_round_trip(state in any::<[u32; 14]>(), older in any::<[u32; 12]>()) {
        let mut world = world([0; 6], Vec::new());
        put(&mut world.memory, 0x100, &state);
        prop_assert_eq!(set_description1(world.figures(), (ComObject(7), Va::new(0x100))), Ok(Answer::new(0)));
        prop_assert_eq!(get_description1(world.figures(), (ComObject(7), Va::new(0x140))), Ok(Answer::new(0)));
        prop_assert_eq!(words(&mut world.memory, 0x140, 14), state.to_vec());
        put(&mut world.memory, 0x100, &older);
        prop_assert_eq!(set_description(world.figures(), (ComObject(7), Va::new(0x100))), Ok(Answer::new(0)));
        prop_assert_eq!(get_description1(world.figures(), (ComObject(7), Va::new(0x140))), Ok(Answer::new(0)));
        prop_assert_eq!(words(&mut world.memory, 0x140, 14), [&older[..], &state[12..]].concat());
        prop_assert!(get_description1(world.figures(), (ComObject(1), Va::new(0x140))).is_err());
        prop_assert!(set_description1(world.figures(), (ComObject(7), Va::new(0))).is_err());
    }
}

proptest! {
    #[test]
    fn bounds_are_written(edges in prop::collection::vec(-100i16..100, 4)) {
        let bits = [0, 1, 2, 3].map(|at| f32::from(edges[at]).to_bits());
        let mut world = world([bits[0], bits[1], bits[2], bits[3], 0, 0], Vec::new());
        let out = Va::new(0x100);
        let ordered = [edges[0].min(edges[2]), edges[1].min(edges[3]), edges[0].max(edges[2]), edges[1].max(edges[3])];
        prop_assert_eq!(get_bounds(world.figures(), (ComObject(1), Va::new(0), out)), Ok(Answer::new(0)));
        prop_assert_eq!(words(&mut world.memory, 0x100, 4), ordered.map(|edge| f32::from(edge).to_bits()).to_vec());
        prop_assert_eq!(get_bounds(world.figures(), (ComObject(2), Va::new(0), out)), Ok(Answer::new(0x8899_0001)));
        prop_assert!(get_bounds(world.figures(), (ComObject(3), Va::new(0), out)).is_err());
        prop_assert!(get_bounds(world.figures(), (ComObject(1), Va::new(0), Va::new(0))).is_err());
    }
}

proptest! {
    #[test]
    fn points_are_judged(x in -100i16..100, y in -100i16..100) {
        let bits = [0.0f32, 0.0, 10.0, 10.0].map(f32::to_bits);
        let mut world = world([bits[0], bits[1], bits[2], bits[3], 0, 0], Vec::new());
        let (out, none) = (Va::new(0x100), Va::new(0));
        let point = |value: i16| Real::of(f32::from(value));
        let zero = Real::ZERO;
        let inside = (0..=10).contains(&x) && (0..=10).contains(&y);
        prop_assert_eq!(fill_contains_point(world.figures(), (ComObject(1), point(x), point(y), none, zero, out)), Ok(Answer::new(0)));
        prop_assert_eq!(words(&mut world.memory, 0x100, 1), vec![u32::from(inside)]);
        prop_assert_eq!(fill_contains_point(world.figures(), (ComObject(2), point(x), point(y), none, zero, out)), Ok(Answer::new(0x8899_0001)));
        prop_assert!(fill_contains_point(world.figures(), (ComObject(1), point(x), point(y), none, zero, none)).is_err());
    }
}

proptest! {
    #[test]
    fn sizes_are_measured(across in 0i16..100, down in 0i16..100) {
        let bits = [0.0f32, 0.0, f32::from(across), f32::from(down)].map(f32::to_bits);
        let mut world = world([bits[0], bits[1], bits[2], bits[3], 0, 0], Vec::new());
        let (out, none) = (Va::new(0x100), Va::new(0));
        prop_assert_eq!(compute_area(world.figures(), (ComObject(1), none, Real::ZERO, out)), Ok(Answer::new(0)));
        prop_assert_eq!(words(&mut world.memory, 0x100, 1), vec![(f32::from(across) * f32::from(down)).to_bits()]);
        prop_assert_eq!(compute_length(world.figures(), (ComObject(1), none, Real::ZERO, out)), Ok(Answer::new(0)));
        prop_assert_eq!(words(&mut world.memory, 0x100, 1), vec![(2.0 * (f32::from(across) + f32::from(down))).to_bits()]);
        prop_assert_eq!(compute_length(world.figures(), (ComObject(2), none, Real::ZERO, out)), Ok(Answer::new(0x8899_0001)));
        prop_assert!(compute_area(world.figures(), (ComObject(1), none, Real::ZERO, none)).is_err());
    }
}
