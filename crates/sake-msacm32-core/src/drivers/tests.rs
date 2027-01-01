//! 手順の性質: 駆動部が何を答えても、手順は限られた数の知らせで終わり、同じ答えには同じ終わりになる。

use sake_winapi::encoding::Encoding;
use proptest::prelude::*;

use sake_winapi::guest::Va;
use sake_winapi::portable::HandleOut;
use sake_winapi::word::Word;

use super::{Beginning, Done, OpenArgs, Operation, StreamHead, Suggestion, walk};
use crate::script::{Answer, Script, Stop, Want, Whom};
use crate::state::{Begun, Buffers, Candidate};

/// 手順が知らせを送れる回数の上限。
const MOST: usize = 200;

fn whom(seed: u32) -> Whom {
    let width = if seed.is_multiple_of(4) { Word::Wide } else { Word::Narrow };
    Whom { procedure: seed, module: seed, owner: seed, instance: seed, width }
}

fn others(seed: u32) -> Vec<Whom> {
    (0..seed % 3).map(whom).collect()
}

fn text(seed: u32) -> Encoding {
    if seed.is_multiple_of(2) { Encoding::Ansi } else { Encoding::Wide }
}

fn begun(seed: u32) -> Begun {
    Begun { serial: seed, whom: whom(seed), at: 0x1000, owned: seed.is_multiple_of(2) }
}

fn head(seed: u32) -> StreamHead {
    StreamHead { at: 0x2000, status: seed, buffers: Buffers { source: 1, given: seed, target: 2, room: seed } }
}

fn beginning(seed: u32) -> Beginning {
    let candidates = (0..seed % 3).map(|serial| if serial == 1 { Candidate::BuiltIn } else { Candidate::Own { serial, whom: whom(serial) } }).collect();
    let opened = (seed.is_multiple_of(2)).then(|| (seed, whom(seed)));
    Beginning { tag: 1, kind: 1, formats: vec![0; 40], second: 20, size: 18, callback: 0, instance: 0, flags: seed % 8, handle: 7, opened, candidates }
}

fn suggestion(seed: u32) -> Suggestion {
    let built_in = (seed.is_multiple_of(2)).then(|| (0, vec![(0, vec![1, 2])]));
    let sizer = (!seed.is_multiple_of(3)).then(|| (whom(seed), 1));
    Suggestion { from: 0x3000, given: 18, to: 0x4000, room: seed, flags: seed, sizer, before: others(seed), built_in, after: others(seed >> 2), searching: seed.is_multiple_of(5), implied: seed.is_multiple_of(7) }
}

fn operation(pick: u32, seed: u32) -> Operation {
    let args = OpenArgs { out: HandleOut::narrow(Va::new(1)), driver: 0, from: 2, to: 3, filter: 0, callback: 0, instance: 0, flags: 0 };
    match pick {
        0 => Operation::Add { serial: seed, whom: whom(seed), global: seed.is_multiple_of(2), others: others(seed), out: HandleOut::narrow(Va::new(1)), kind: text(seed) },
        1 => Operation::Remove { serial: seed, whom: whom(seed), others: (seed.is_multiple_of(2)).then(|| others(seed)) },
        3 => Operation::Leave { everyone: others(seed) },
        4 => Operation::Open { serial: seed, whom: whom(seed), out: HandleOut::narrow(Va::new(1)) },
        5 => Operation::Close { handle: seed, whom: whom(seed) },
        6 => Operation::Details { whom: whom(seed), local: 0, out: 1, size: seed, kind: text(seed) },
        7 => Operation::Tag { whom: whom(seed), index: seed, tag: seed, flags: seed, out: 1, kind: text(seed), quiet: seed.is_multiple_of(2) },
        8 => Operation::Suggest(suggestion(seed)),
        9 => Operation::Begin { asked: beginning(seed), args, quiet: seed.is_multiple_of(2) },
        10 => Operation::Size { begun: begun(seed), bytes: seed, back: seed.is_multiple_of(2), out: 1 },
        11 => Operation::Prepare { handle: seed, begun: begun(seed), head: head(seed) },
        12 => Operation::Convert { begun: begun(seed), head: head(seed), flags: seed },
        13 => Operation::Unprepare { handle: seed, begun: begun(seed), head: head(seed), before: head(seed >> 1).buffers },
        _ => Operation::End { handle: seed, begun: begun(seed) },
    }
}

/// 答え `answers` を順に返して進め、終わりか断りまでの答えの数を返す。
fn drive(operation: &Operation, answers: &[(u32, Vec<u8>)]) -> Result<(Vec<Answer>, bool), TestCaseError> {
    let mut past = Vec::new();
    for (value, block) in answers.iter().cycle().take(MOST) {
        let outcome = walk(&mut Script::new(&past), operation);
        match outcome {
            Ok(done) => return Ok((past, matches!(done, Done::Left) == matches!(operation, Operation::Leave { .. }))),
            Err(Stop::Refuse(_)) => return Ok((past, true)),
            Err(Stop::Want(Want::Send { .. })) => past.push(Answer { value: *value, block: block.clone() }),
            Err(Stop::Want(_)) => past.push(Answer { value: 0x5000, block: block.clone() }),
        }
    }
    Err(TestCaseError::fail("手順が終わらない"))
}

proptest! {
    #[test]
    fn prop_the_driver_operations_end_for_any_answers(pick in 0_u32..15, seed in any::<u32>(), answers in proptest::collection::vec((prop_oneof![Just(0_u32), Just(1), Just(8), any::<u32>()], proptest::collection::vec(any::<u8>(), 0x708)), 1..5)) {
        let operation = operation(pick, seed);
        prop_assert!(!operation.api().is_empty());
        let (past, shaped) = drive(&operation, &answers)?;
        prop_assert!(shaped);
        let (again, _) = drive(&operation, &answers)?;
        prop_assert_eq!(past, again);
    }
}
