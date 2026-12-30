//! CanConvert の性質。

use std::num::NonZeroU32;

use kome::{InstanceId, ProcessId};
use proptest::prelude::*;
use sake_ordered::BTreeMap;

use super::*;
use crate::format::guid_of;
use crate::object::{Face, Object};
use crate::testing::word;

/// 物と、二つの GUID と、出力先。
const THIS: u32 = 0x1000;
const FROM: u32 = 0x3000;
const TO: u32 = 0x3100;
const OUT: u32 = 0x4000;

/// 尋ねられた回数。
struct Asked(u32);

impl Inking for &mut Asked {
    fn ink_asked(&mut self) -> bool {
        self.0 = self.0.saturating_add(1);
        self.0 == 1
    }
}

const fn unregistered(_: [u8; 16]) -> Component {
    Component::Unregistered
}

/// `at` 番目の形式の GUID。並びの外は知らない GUID。
fn guid(at: usize) -> [u8; 16] {
    Format::ALL.get(at).map_or([0; 16], |&format| guid_of(format))
}

proptest! {
    #[test]
    fn only_known_pairs_convert(from in 0..=Format::ALL.len(), to in 0..=Format::ALL.len()) {
        let mut objects = Objects::default();
        objects.insert(Face::Factory, THIS, Object::Factory);
        let mut memory: BTreeMap<u32, u8> = (FROM..).zip(guid(from)).chain((TO..).zip(guid(to))).chain((OUT..OUT + 4).map(|at| (at, 0xcc))).collect();
        let mut listed = Listed::Nothing;
        let mut asked = Asked(0);
        let guest = Guest::new(&mut memory, ProcessId::saved(1, NonZeroU32::MIN, InstanceId::new(1)));
        let state = State { objects: &objects, listed: &mut listed, inking: &mut asked, component: unregistered, guest };
        let done = can_convert(state, (ComObject(THIS), Va::new(FROM), Va::new(TO), Va::new(OUT)));
        let known = from < Format::ALL.len() && to < Format::ALL.len();
        prop_assert_eq!(done.map(|answer| answer.value), Ok(0));
        prop_assert_eq!(word(&memory, OUT), u32::from(known));
        let cmyk = |at| Format::ALL.get(at) == Some(&Format::Cmyk32);
        prop_assert_eq!(asked.0 == 1, known && from != to && (cmyk(from) || cmyk(to)));
    }
}
