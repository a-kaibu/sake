use std::num::NonZeroU32;

use kome::{InstanceId, ProcessId};
use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_winapi::args::{ComObject, DataLength};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use super::*;
use crate::cases::WindowscodecsCase;
use crate::testing::{bytes, word};

/// 読み手の物と出力先。
const THIS: ComObject = ComObject(0x1000);
const TEXT: u32 = 0x4000;
const COUNT: u32 = 0x4800;

struct One {
    path: Vec<u16>,
    rewound: bool,
    position: Position,
}

impl Listings for One {
    fn located(&self, at: u32) -> Option<Located> {
        (at == THIS.0).then(|| Located { format: [5; 16], path: self.path.clone() })
    }

    fn rewind(&mut self, at: u32) -> bool {
        self.rewound |= at == THIS.0;
        at == THIS.0
    }

    fn position(&self, at: u32) -> Option<Position> {
        (at == THIS.0).then_some(self.position)
    }

    fn advance(&mut self, _at: u32, to: usize) {
        self.position.at = to;
    }
}

const START: Position = Position { at: 0, len: 0, read: Read::Reached(0) };

struct World(BTreeMap<u32, u8>);

impl World {
    fn new() -> Self {
        let mut memory = BTreeMap::new();
        for at in (TEXT..TEXT + 0x100).chain(COUNT..COUNT + 4) {
            memory.insert(at, 0xcc);
        }
        Self(memory)
    }

    fn call(&mut self, one: &mut One, call: impl FnOnce(State<'_>) -> Result<Answer, Halt>) -> Result<u32, Halt> {
        let guest = Guest::new(&mut self.0, ProcessId::saved(1, NonZeroU32::MIN, InstanceId::new(1)));
        call(State { listings: one, guest }).map(|answer| answer.value)
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 居場所は、全体なら "/"。数は終わりの 0 を含み、置き場が足りなければ何も書かない。
    #[test]
    fn the_reader_tells_its_place(path in prop::collection::vec(1_u16..100, 0..6), room in 0_u32..10, text in any::<bool>(), count in any::<bool>()) {
        let mut one = One { path: path.clone(), rewound: false, position: START };
        let mut spelled = if path.is_empty() { vec![u16::from(b'/')] } else { path };
        spelled.push(0);
        let len = u32::try_from(spelled.len()).unwrap();
        let text_at = Va::new(if text { TEXT } else { 0 });
        let count_at = Va::new(if count { COUNT } else { 0 });
        let mut world = World::new();
        let answered = world.call(&mut one, |state| get_location(state, (THIS, DataLength(room), text_at, count_at)));
        let short = text && room < len;
        let expected = if !count { 0x8007_0057 } else if short { 0x8898_2f8c } else { 0 };
        prop_assert_eq!(answered, Ok(expected));
        let written = expected == 0 && text;
        let kept: Vec<u8> = if written { spelled.iter().flat_map(|unit| unit.to_le_bytes()).collect() } else { vec![0xcc; 2] };
        prop_assert_eq!(bytes(&world.0, TEXT, u32::try_from(kept.len()).unwrap()), kept);
        prop_assert_eq!(word(&world.0, COUNT), if expected == 0 { len } else { 0xcccc_cccc });
        let mut world = World::new();
        world.call(&mut one, |state| get_container_format(state, (THIS, text_at))).unwrap();
        prop_assert_eq!(bytes(&world.0, TEXT, 16), vec![if text { 5 } else { 0xcc }; 16]);
    }

    /// 列挙でない物の Reset は止まる。
    #[test]
    fn reset_rewinds_only_a_listing(other in any::<u32>()) {
        let mut one = One { path: Vec::new(), rewound: false, position: START };
        let mut world = World::new();
        let answered = world.call(&mut one, |state| reset(state, (ComObject(other),)));
        let stopped = Err(Halt::Refused(WindowscodecsCase::NotWicObject.into()));
        prop_assert_eq!(answered, if other == THIS.0 { Ok(0) } else { stopped });
        prop_assert_eq!(one.rewound, other == THIS.0);
        prop_assert_eq!(world.call(&mut one, |state| reset(state, (THIS,))), Ok(0));
        prop_assert!(one.rewound);
    }

    /// 進めるのは並びの中だけで、読んでいない所へは進まない。
    #[test]
    fn skip_moves_only_over_what_was_read(at in 0_usize..6, len in 0_usize..6, count in 0_u32..8, reached in 0_usize..6, whole in any::<bool>(), opened in any::<bool>()) {
        let read = if whole { Read::Reached(reached) } else { Read::Opened(opened) };
        let mut one = One { path: Vec::new(), rewound: false, position: Position { at, len, read } };
        let mut world = World::new();
        let answered = world.call(&mut one, |state| skip(state, (THIS, DataLength(count))));
        let to = at.wrapping_add(usize::try_from(count).unwrap());
        let seen = if whole { reached >= to } else { opened };
        let expected = if to > len {
            Err(Halt::Refused(WindowscodecsCase::SkippedPast.into()))
        } else if count != 0 && !seen {
            Err(Halt::Refused(WindowscodecsCase::Metadata.into()))
        } else {
            Ok(0)
        };
        prop_assert_eq!(one.position.at, if expected == Ok(0) { to } else { at });
        prop_assert_eq!(answered, expected);
    }
}
