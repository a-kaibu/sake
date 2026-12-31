use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_winapi::args::{Capacity, DataLength, MovieNumber, Number};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use super::output::{bit_rate, decode, draw, sound};
use super::{Movies, View, close, end, facts, feed, full, open, rewind, tail};

/// 動画の表と、そのメモリ。
struct World {
    memory: BTreeMap<u32, u8>,
    movies: Movies,
}

impl World {
    fn new(bytes: &[u8]) -> World {
        let memory = (0x1000..).zip(bytes.iter().copied()).chain((0x2000..0x2200).map(|at| (at, 0xCC))).collect();
        World { memory, movies: Movies::default() }
    }

    fn view(&mut self) -> View<'_> {
        View { guest: Guest::sole(&mut self.memory), movies: &mut self.movies }
    }
}

/// 戻り値。
fn value(answer: Result<Answer, Halt>) -> Result<u32, Halt> {
    answer.map(|answer| answer.value)
}

proptest! {
    #[test]
    fn each_movie_has_its_own_number(count in 1_u32..6) {
        let mut world = World::new(&[]);
        for wanted in 1..=count {
            prop_assert_eq!(value(open(world.view(), ())), Ok(wanted));
        }
        prop_assert_eq!(value(close(world.view(), (MovieNumber(1),))), Ok(0));
        prop_assert!(close(world.view(), (MovieNumber(1),)).is_err());
        prop_assert_eq!(value(open(world.view(), ())), Ok(count.wrapping_add(1)));
    }

    #[test]
    fn what_is_fed_is_answered(bytes in prop::collection::vec(any::<u8>(), 0..64)) {
        let mut world = World::new(&bytes);
        let id = MovieNumber(open(world.view(), ()).unwrap().value);
        let size = DataLength(u32::try_from(bytes.len()).unwrap());
        let fed = feed(world.view(), (id, Va::new(0x1000), size));
        prop_assert!(!matches!(fed, Err(Halt::Fault(_))));
        prop_assert!(matches!(value(full(world.view(), (id,))), Ok(0 | 1)));
        if fed.is_ok() {
            prop_assert!(!matches!(tail(world.view(), (id, Va::new(0x1000), size)), Err(Halt::Fault(_))));
            prop_assert!(!matches!(facts(world.view(), (id, Va::new(0x2000))), Err(Halt::Fault(_))));
            prop_assert!(!matches!(end(world.view(), (id,)), Err(Halt::Fault(_))));
            let decoded = value(decode(world.view(), (id, Va::new(0x2000))));
            prop_assert!(decoded != Ok(1));
            let sounded = value(sound(world.view(), (id, Va::new(0x2000), Capacity(16), Va::new(0x2100))));
            prop_assert!(sounded != Ok(1));
        }
        prop_assert!(draw(world.view(), (id, Number(32), Va::new(0x2000))).is_err());
        prop_assert!(!matches!(rewind(world.view(), (id,)), Err(Halt::Fault(_))));
    }

    #[test]
    fn the_bit_rate_is_answered(bytes in 0_u32..100_000, period in 0_u32..1_000_000) {
        let mut world = World::new(&[]);
        let wanted = crate::stream::bit_rate(bytes, crate::stream::Moment(i64::from(period)));
        let answered = value(bit_rate(world.view(), (DataLength(bytes), Number(period))));
        prop_assert_eq!(answered.ok(), wanted);
    }
}
