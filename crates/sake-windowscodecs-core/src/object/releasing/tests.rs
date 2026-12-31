use proptest::prelude::*;
use sake_ordered::BTreeMap;

use super::*;

/// 物 `at` の表は `at + 0x1000`、Release はその番地。
fn memory(objects: &[u32]) -> BTreeMap<u32, u8> {
    let word = |at: u32, value: u32| (at..).zip(value.to_le_bytes());
    objects.iter().flat_map(|&at| word(at, at.wrapping_add(0x1000)).chain(word(at.wrapping_add(0x1008), at.wrapping_add(0x2000)))).collect()
}

fn lent(memory: &mut BTreeMap<u32, u8>) -> State<'_> {
    State { guest: Guest::sole(memory), word: sake_winapi::word::Word::Narrow }
}

/// 頼まれた順の呼び先と、最後の答え。
fn released(left: u32, held: &[u32], streams: &[u32]) -> (Vec<u32>, u32) {
    let all: Vec<u32> = held.iter().chain(streams).copied().collect();
    let mut memory = memory(&all);
    let Ok(Step::Ask(Wanted::Drop { .. }, mut next)) = Release::start(lent(&mut memory), (ComObject(1),)) else { panic!("頼みが無い") };
    let mut supplied = Supplied::Dropped { left, held: held.to_vec(), streams: streams.to_vec() };
    let mut calls = Vec::new();
    loop {
        match Release::resume(lent(&mut memory), next, supplied) {
            Ok(Step::Done(answer)) => return (calls, answer.value),
            Ok(Step::Ask(Wanted::Call(call), after)) => {
                calls.push(call.target);
                next = after;
                supplied = Supplied::Returned(Returned { value: 0, blocks: Vec::new() });
            }
            other => panic!("続きが違う: {other:?}"),
        }
    }
}

proptest! {
    #[test]
    fn held_objects_are_released_once_the_object_is_gone(left in 0_u32..3, held in prop::collection::vec(1_u32..8, 0..3), streams in prop::collection::vec(8_u32..16, 0..3)) {
        let at = |numbers: &[u32]| numbers.iter().map(|number| number.wrapping_mul(0x10_0000)).collect::<Vec<_>>();
        let (held, streams) = (at(&held), at(&streams));
        let (calls, value) = released(left, &held, &streams);
        let kept: &[u32] = if left == 0 { &held } else { &[] };
        let expected: Vec<u32> = kept.iter().chain(&streams).map(|object| object.wrapping_add(0x2000)).collect();
        prop_assert_eq!(calls, expected);
        prop_assert_eq!(value, left);
    }
}
