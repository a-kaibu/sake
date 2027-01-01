//! 文字列の命令の行き先。

use core::num::NonZeroU32;

use kome::{InstanceId, ThreadId};
use proptest::prelude::*;

use super::*;
use crate::words::Reach;

/// 番号 `number` のスレッド。
fn thread(number: u32) -> ThreadId {
    ThreadId::saved(number, NonZeroU32::MIN, InstanceId::new(1))
}

/// 名前 `a1`・`a2`… を番号順に開いた表。`owners` は開いたスレッドの番号、`itself` はその番号を play が開いた。
struct Table {
    owners: Vec<u32>,
    itself: u32,
}

impl DeviceNames for Table {
    fn device_named(&self, name: &str) -> Option<(u32, ThreadId)> {
        self.owned().into_iter().find(|(id, _)| name.eq_ignore_ascii_case(&format!("a{id}"))).and_then(|(id, owner)| Some((id, owner?)))
    }
}

impl OpenDevices for Table {
    fn opened_itself(&self, id: u32) -> bool {
        id == self.itself
    }

    fn owned(&self) -> Vec<(u32, Option<ThreadId>)> {
        (1..).zip(&self.owners).map(|(id, owner)| (id, Some(thread(*owner)))).collect()
    }
}

/// 命令 `text` の行き先。呼ぶのはスレッド 1。
fn routed(table: &Table, movie_open: bool, text: &str) -> Result<Route, Halt> {
    route(Devices { waves: table, movie_open, thread: thread(1) }, Line::read(text))
}

/// 扱わない訳。
fn no(case: MciCase) -> Result<Route, Halt> {
    Err(Halt::Refused(case.into()))
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn prop_open_names_reach_their_device(owners in proptest::collection::vec(1u32..3, 1..4), itself in 0u32..4, movie: bool, wait: bool) {
        let table = Table { owners, itself };
        let tail = if wait { " wait" } else { "" };
        for (id, owner) in (1..).zip(&table.owners) {
            let play = routed(&table, movie, &format!("play A{id}{tail}"));
            let reached = Route::Device { id, opened_itself: id == itself, order: Order::Play(Reach::default()), wait, notify: false };
            prop_assert_eq!(play, if *owner == 1 { Ok(reached) } else { no(MciCase::MciOfOtherThread) });
            if *owner == 1 {
                prop_assert_eq!(routed(&table, movie, &format!("pause a{id} notify")), no(MciCase::UnmeasuredMciNotify));
                prop_assert_eq!(routed(&table, movie, &format!("stop a{id} now")), Ok(Route::Reject(Code::UnrecognizedKeyword)));
            }
        }
        let every = routed(&table, movie, "close all");
        let expected = if movie {
            no(MciCase::DeviceTypeOrEmptyName)
        } else if table.owners.iter().all(|owner| *owner == 1) {
            Ok(Route::CloseAll((1..).zip(&table.owners).map(|(id, _)| id).collect()))
        } else {
            no(MciCase::MciOfOtherThread)
        };
        prop_assert_eq!(every, expected);
        prop_assert_eq!(routed(&table, movie, "play all"), no(MciCase::DeviceTypeOrEmptyName));
    }

    #[test]
    fn prop_unopened_names_follow_their_kind(stem in "[b-z]{1,6}", wait: bool) {
        let table = Table { owners: Vec::new(), itself: 0 };
        let tail = if wait { " wait" } else { "" };
        let file = format!("{stem}.wav");
        let open = routed(&table, false, &format!("open {file} alias {stem}"));
        prop_assert_eq!(open, Ok(Route::Open { name: file.clone(), opening: Opening { kind: None, alias: Some(stem.clone()) } }));
        prop_assert_eq!(routed(&table, false, &format!("open {file} notify")), no(MciCase::UnmeasuredMciNotify));
        let play = routed(&table, false, &format!("play {file}{tail}"));
        prop_assert_eq!(play, Ok(Route::AutoOpen { name: file.clone(), order: Order::Play(Reach::default()), wait }));
        prop_assert_eq!(routed(&table, false, &format!("stop {file}")), no(MciCase::UnmeasuredAutoOpen));
        prop_assert_eq!(routed(&table, false, &format!("close {file}")), Ok(Route::Miss));
        prop_assert_eq!(routed(&table, false, &format!("play {stem}x{tail}")), Ok(Route::Miss));
        prop_assert_eq!(routed(&table, false, &format!("play {stem}x notify")), Ok(Route::Reject(Code::NotifyOnAutoOpen)));
        prop_assert_eq!(routed(&table, false, "play waveaudio"), no(MciCase::DeviceTypeOrEmptyName));
        prop_assert_eq!(routed(&table, false, &format!("dance {stem}")), Ok(Route::Reject(Code::UnrecognizedCommand)));
    }
}
