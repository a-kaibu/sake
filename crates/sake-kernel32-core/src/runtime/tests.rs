//! C のランタイムの渡す組を、偽のメモリから読ませる。

use proptest::prelude::*;
use sake_core::end::Broken;
use sake_mem::guest::Va;
use sake_ordered::BTreeMap;
use sake_winapi::guest::Guest;
use sake_winapi::step::{Halt, Step};

use super::known::KNOWN;
use super::{CrtUnsupported, LIMIT, known};
use crate::thread::leaving::{Departure, Leave as _, Turn};

const API: u32 = 0x1000;
const CASE: u32 = 0x2000;

/// 二つの文字列を置いて呼ぶ。
fn stopped(api: &[u8], case: &[u8]) -> Result<Turn, Halt> {
    let mut memory: BTreeMap<u32, u8> = [(API, api), (CASE, case)].into_iter().flat_map(|(at, text)| (at..).zip(text.iter().copied().chain([0]))).collect();
    CrtUnsupported::leave(Guest::sole(&mut memory), (Va::new(API), Va::new(CASE)))
}

/// 知らない組か読めない文字列で止まったか。
const fn broken(turn: &Result<Turn, Halt>) -> bool {
    matches!(turn, Err(Halt::Broken(Broken::State(_))))
}

/// 表の組に重なりは無い。
#[test]
fn every_pair_is_listed_once() {
    for (index, pair) in KNOWN.iter().enumerate() {
        assert_eq!(KNOWN.iter().position(|other| other == pair), Some(index), "{pair:?}");
    }
}

proptest! {
    #[test]
    fn only_a_known_pair_stops_as_unsupported(api in prop::sample::select(KNOWN.as_slice()), case in prop::sample::select(KNOWN.as_slice()), cut in any::<bool>()) {
        let (name, text) = (api.api.as_bytes(), case.case.text().as_bytes());
        prop_assert_eq!(stopped(api.api.as_bytes(), api.case.text().as_bytes()), Ok(Step::Ask(Departure::Stop { api: api.api, case: api.case.into() }, ())));
        prop_assert_eq!(broken(&stopped(name, text)), known(name, text).is_none());
        let text = if cut { &text[1..] } else { b"" };
        prop_assert!(broken(&stopped(name, text)));
    }

    #[test]
    fn a_text_beyond_the_limit_is_an_internal_failure(extra in 0_usize..8) {
        let pair = &KNOWN[0];
        prop_assert!(broken(&stopped(&vec![b'a'; LIMIT.saturating_add(extra)], pair.case.text().as_bytes())));
    }
}
