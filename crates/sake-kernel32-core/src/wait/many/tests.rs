use std::cell::RefCell;

use proptest::prelude::*;

use super::{Mine, Taken, Target, any as split_any, countable, every, placed, repeated};

/// 合図も鍵も少なくして、同じものが重なるようにする。鍵が 9 以上なら尋ねられたときに失敗する。
fn found() -> impl Strategy<Value = Vec<Target<u8, u8>>> {
    proptest::collection::vec((0u8..8, proptest::option::weighted(0.4, 0u8..10)), 0..12)
        .prop_map(|rows| (0u32..).zip(rows).map(|(index, (object, mutex))| Target { object, index, mutex }).collect())
}

/// 持っている鍵の表 (ビット) で答え、尋ねられた順を記録する。
fn holds(mine: u8, asked: &RefCell<Vec<u8>>) -> impl FnMut(u8) -> Result<bool, u8> + '_ {
    move |key| {
        asked.borrow_mut().push(key);
        if key >= 8 { Err(key) } else { Ok(mine & (1 << key) != 0) }
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn plans_match_the_slow_reading(found in found(), mine in any::<u8>()) {
        let doubled = (0..found.len()).any(|a| (0..a).any(|b| found[a].object == found[b].object));
        prop_assert_eq!(repeated(&found), doubled);
        // 「どれか」: 持っている鍵か失敗する鍵の、最も前の位置まで。
        let stop = found.iter().position(|target| target.mutex.is_some_and(|key| key >= 8 || mine & (1 << key) != 0));
        let before = &found[..stop.unwrap_or(found.len())];
        let asked = RefCell::new(Vec::new());
        let got = split_any(&found, holds(mine, &asked));
        prop_assert_eq!(asked.into_inner(), found[..stop.map_or(found.len(), |place| place.saturating_add(1))].iter().filter_map(|target| target.mutex).collect::<Vec<_>>());
        match stop.and_then(|place| found[place].mutex.map(|key| Mine { key, index: found[place].index })) {
            Some(Mine { key, .. }) if key >= 8 => prop_assert_eq!(got.err(), Some(key)),
            held => {
                let got = got.map_err(|_| TestCaseError::fail("失敗しない鍵"))?;
                prop_assert_eq!(got.held, held);
                let first: Vec<_> = before.iter().filter(|target| before.iter().find(|other| other.object == target.object) == Some(*target)).copied().collect();
                prop_assert_eq!(got.waiting.targets, first);
                prop_assert!(got.waiting.owned.is_empty());
            }
        }
        // 「全て」: 持っている鍵とその他に分ける。
        let failing = found.iter().filter_map(|target| target.mutex).find(|&key| key >= 8);
        let got = every(&found, holds(mine, &RefCell::new(Vec::new())));
        if let Some(key) = failing {
            prop_assert_eq!(got.err(), Some(key));
        } else {
            let got = got.map_err(|_| TestCaseError::fail("失敗しない鍵"))?;
            let held = |target: &Target<u8, u8>| target.mutex.is_some_and(|key| mine & (1 << key) != 0);
            prop_assert_eq!(got.targets, found.iter().filter(|target| !held(target)).copied().collect::<Vec<_>>());
            prop_assert_eq!(got.owned, found.iter().filter(|target| held(target)).filter_map(|target| target.mutex).collect::<Vec<_>>());
        }
    }
}

#[test]
fn counts_and_places() {
    assert_eq!([countable(0), countable(1), countable(64), countable(65)], [false, true, true, false]);
    assert_eq!([placed(Taken::Released, 63), placed(Taken::Abandoned, 1), placed(Taken::Abandoned, u32::MAX)], [Some(63), Some(0x81), None]);
}
