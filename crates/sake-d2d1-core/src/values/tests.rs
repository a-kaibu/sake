use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_vector::brush::Look;
use sake_vector::real::Real;
use sake_winapi::args::ComObject;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use super::*;
use crate::tests::{process, put, words};

/// 番地 1 は単色、2 は線形、3 は円形、4 はレイヤー。9 は色の並び。
struct Held {
    looks: [Look; 3],
    color: [Real; 4],
    start: [Real; 2],
    end: [Real; 2],
    center: [Real; 2],
    offset: [Real; 2],
    radius: [Real; 2],
    size: [Real; 2],
    refs: u32,
}

impl References for Held {
    fn add_ref(&mut self, at: u32) -> Result<(), Halt> {
        if at != 9 {
            return Err(Halt::Refused(D2d1Case::NotObject.into()));
        }
        self.refs = self.refs.wrapping_add(1);
        Ok(())
    }
}

impl Brushes for Held {
    fn look(&mut self, at: u32) -> Option<&mut Look> {
        self.looks.get_mut(usize::try_from(at.checked_sub(1)?).ok()?)
    }

    fn color(&mut self, at: u32) -> Option<&mut [Real; 4]> {
        (at == 1).then_some(&mut self.color)
    }

    fn linear(&mut self, at: u32) -> Option<Linear<'_>> {
        (at == 2).then_some(Linear { start: &mut self.start, end: &mut self.end, stops: 9 })
    }

    fn radial(&mut self, at: u32) -> Option<Radial<'_>> {
        (at == 3).then_some(Radial { center: &mut self.center, offset: &mut self.offset, radius: &mut self.radius, stops: 9 })
    }

    fn layer(&self, at: u32) -> Option<[Real; 2]> {
        (at == 4).then_some(self.size)
    }
}

struct World {
    held: Held,
    memory: BTreeMap<u32, u8>,
}

fn world() -> World {
    let zero = [Real::ZERO; 2];
    let held = Held { looks: [Look::PLAIN; 3], color: [Real::ZERO; 4], start: zero, end: zero, center: zero, offset: zero, radius: zero, size: zero, refs: 0 };
    World { held, memory: (0x100..0x140).map(|at| (at, 0xEE)).collect() }
}

impl World {
    fn values(&mut self) -> Values<'_> {
        Values { brushes: &mut self.held, guest: Guest::new(&mut self.memory, process()) }
    }

    fn put(&mut self, at: u32, words: &[u32]) {
        put(&mut self.memory, at, words);
    }

    fn words(&mut self, at: u32, count: u32) -> Vec<u32> {
        words(&mut self.memory, at, count)
    }
}

fn not_object() -> Result<Answer, Halt> {
    Err(Halt::Refused(D2d1Case::NotObject.into()))
}

fn real(bits: u32) -> Real {
    Real::from_bits(bits)
}

proptest! {
    #[test]
    fn values_round_trip(words in any::<[u32; 6]>()) {
        let mut world = world();
        let at = Va::new(0x100);
        let [a, b, c, d, _, _] = words;
        for this in 1..4 {
            let this = ComObject(this);
            prop_assert_eq!(set_opacity(world.values(), (this, real(a))), Ok(Answer::new(0)));
            prop_assert_eq!(get_opacity(world.values(), (this,)), Ok(Answer::single(a)));
            world.put(0x100, &words);
            prop_assert_eq!(set_transform(world.values(), (this, at)), Ok(Answer::new(0)));
            prop_assert_eq!(get_transform(world.values(), (this, Va::new(0x120))), Ok(Answer::new(0)));
            prop_assert_eq!(world.words(0x120, 6), words.to_vec());
        }
        world.put(0x100, &words);
        prop_assert_eq!(set_color(world.values(), (ComObject(1), at)), Ok(Answer::new(0)));
        prop_assert_eq!(get_color(world.values(), (ComObject(1), Va::new(0x120))), Ok(Answer::new(0x120)));
        prop_assert_eq!(world.words(0x120, 4), vec![a, b, c, d]);
        type Set = fn(Values<'_>, (ComObject, Real, Real)) -> Result<Answer, Halt>;
        type Get = fn(Values<'_>, (ComObject, Va)) -> Result<Answer, Halt>;
        let points: [(u32, Set, Get); 4] = [(2, set_start_point, get_start_point), (2, set_end_point, get_end_point), (3, set_center, get_center), (3, set_gradient_origin_offset, get_gradient_origin_offset)];
        for (index, (this, set, get)) in (0u32..).zip(points) {
            let point = [a.wrapping_add(index), b.wrapping_add(index)];
            prop_assert_eq!(set(world.values(), (ComObject(this), real(point[0]), real(point[1]))), Ok(Answer::new(0)));
            prop_assert_eq!(get(world.values(), (ComObject(this), at)), Ok(Answer::new(0x100)));
            prop_assert_eq!(world.words(0x100, 2), point.to_vec());
        }
        prop_assert_eq!(set_radius_x(world.values(), (ComObject(3), real(c))), Ok(Answer::new(0)));
        prop_assert_eq!(set_radius_y(world.values(), (ComObject(3), real(d))), Ok(Answer::new(0)));
        prop_assert_eq!(get_radius_x(world.values(), (ComObject(3),)), Ok(Answer::single(c)));
        prop_assert_eq!(get_radius_y(world.values(), (ComObject(3),)), Ok(Answer::single(d)));
        let collections: [(u32, Get); 2] = [(2, get_linear_stop_collection), (3, get_radial_stop_collection)];
        for (index, (this, get)) in collections.into_iter().enumerate() {
            prop_assert_eq!(get(world.values(), (ComObject(this), at)), Ok(Answer::new(0)));
            prop_assert_eq!(world.words(0x100, 1), vec![9]);
            prop_assert_eq!(usize::try_from(world.held.refs).unwrap(), index.wrapping_add(1));
        }
        world.held.size = [real(a), real(b)];
        prop_assert_eq!(get_layer_size(world.values(), (ComObject(4), at)), Ok(Answer::new(0x100)));
        prop_assert_eq!(world.words(0x100, 2), vec![a, b]);
    }

    #[test]
    fn other_kinds_stop(this in 5u32..9) {
        let mut world = world();
        let this = ComObject(this);
        prop_assert_eq!(set_opacity(world.values(), (this, Real::ONE)), not_object());
        prop_assert_eq!(get_color(world.values(), (this, Va::new(0x100))), not_object());
        prop_assert_eq!(set_start_point(world.values(), (this, Real::ONE, Real::ONE)), not_object());
        prop_assert_eq!(get_radius_x(world.values(), (this,)), not_object());
        prop_assert_eq!(get_layer_size(world.values(), (this, Va::new(0x100))), not_object());
        prop_assert_eq!(get_linear_stop_collection(world.values(), (this, Va::new(0x100))), not_object());
        prop_assert!(world.memory.values().all(|byte| *byte == 0xEE));
        prop_assert_eq!(set_color(world.values(), (this, Va::new(0))), Err(Halt::Refused(D2d1Case::NullPointer.into())));
    }
}
