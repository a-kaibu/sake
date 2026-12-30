//! RECT の関数のメモリの読み書きの性質。

use core::num::NonZeroU32;

use kome::{InstanceId, ProcessId};
use proptest::prelude::*;
use sake_geom::{Point, Rect};
use sake_ordered::BTreeMap;
use sake_winapi::args::Coord;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use super::{copy_rect, equal_rect, inflate_rect, intersect_rect, is_rect_empty, offset_rect, set_rect, set_rect_empty, subtract_rect, union_rect};
use crate::rects::{difference, empty, inflate, intersection, offset, union};

const A: u32 = 0x100;
const B: u32 = 0x200;
const OUT: u32 = 0x300;

fn memory() -> BTreeMap<u32, u8> {
    let mut memory = BTreeMap::new();
    for base in [A, B, OUT] {
        for at in base..base.saturating_add(16) {
            memory.insert(at, 0);
        }
    }
    memory
}

fn guest(memory: &mut BTreeMap<u32, u8>) -> Guest<'_> {
    Guest::new(memory, ProcessId::saved(1, NonZeroU32::MIN, InstanceId::new(1)))
}

/// `at` の 16 バイトを読む。
fn stored(memory: &mut BTreeMap<u32, u8>, at: u32) -> Option<Rect<i32>> {
    let bytes = guest(memory).read::<16>(Va::new(at)).ok()?;
    let (words, _) = bytes.as_chunks::<4>();
    let [left, top, right, bottom] = <[[u8; 4]; 4]>::try_from(words).ok()?.map(i32::from_le_bytes);
    Some(Rect { left, top, right, bottom })
}

fn value(answer: Result<Answer, Halt>) -> Result<u32, TestCaseError> {
    match answer {
        Ok(answer) => Ok(answer.value),
        Err(_) => Err(TestCaseError::fail("stopped")),
    }
}

fn edge() -> impl Strategy<Value = i32> {
    prop_oneof![-3i32..4, any::<i32>()]
}

fn rect() -> impl Strategy<Value = Rect<i32>> {
    (edge(), edge(), edge(), edge()).prop_map(|(left, top, right, bottom)| Rect { left, top, right, bottom })
}

fn set(memory: &mut BTreeMap<u32, u8>, at: u32, Rect { left, top, right, bottom }: Rect<i32>) -> Result<u32, TestCaseError> {
    value(set_rect(guest(memory), (Va::new(at), Coord(left), Coord(top), Coord(right), Coord(bottom))))
}

type Call = fn(Guest<'_>, (Va, Va, Va)) -> Result<Answer, Halt>;
type Rule = fn(Rect<i32>, Rect<i32>) -> Rect<i32>;

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn the_edges_written_are_the_arguments(first in rect(), second in rect()) {
        let mut memory = memory();
        prop_assert_eq!(set(&mut memory, A, first)?, 1);
        prop_assert_eq!(set(&mut memory, B, second)?, 1);
        prop_assert_eq!(stored(&mut memory, A), Some(first));
        prop_assert_eq!(value(equal_rect(guest(&mut memory), (Va::new(A), Va::new(B))))?, u32::from(first == second));
        prop_assert_eq!(value(copy_rect(guest(&mut memory), (Va::new(OUT), Va::new(A))))?, 1);
        prop_assert_eq!(stored(&mut memory, OUT), Some(first));
        prop_assert_eq!(value(set_rect_empty(guest(&mut memory), (Va::new(OUT),)))?, 1);
        prop_assert_eq!(stored(&mut memory, OUT), Some(Rect::default()));
    }

    #[test]
    fn the_shapes_match_the_pure_rules(first in rect(), second in rect(), x in edge(), y in edge()) {
        let mut memory = memory();
        set(&mut memory, A, first)?;
        set(&mut memory, B, second)?;
        prop_assert_eq!(value(is_rect_empty(guest(&mut memory), (Va::new(A),)))?, u32::from(empty(first)));
        let rules: [(Call, Rule); 3] = [(union_rect, union), (intersect_rect, intersection), (subtract_rect, difference)];
        for (call, rule) in rules {
            let expected = rule(first, second);
            prop_assert_eq!(value(call(guest(&mut memory), (Va::new(OUT), Va::new(A), Va::new(B))))?, u32::from(!empty(expected)));
            prop_assert_eq!(stored(&mut memory, OUT), Some(expected));
        }
        value(offset_rect(guest(&mut memory), (Va::new(A), Coord(x), Coord(y))))?;
        prop_assert_eq!(stored(&mut memory, A), Some(offset(first, Point { x, y })));
        value(inflate_rect(guest(&mut memory), (Va::new(B), Coord(x), Coord(y))))?;
        prop_assert_eq!(stored(&mut memory, B), Some(inflate(second, Point { x, y })));
    }
}
