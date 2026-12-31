use core::num::NonZeroU32;

use kome::{InstanceId, ProcessId};
use proptest::prelude::*;

use super::{Asker, Cache, Life, Lookup, Policy, Stored, passing, stamp, storable, uncacheable};
use crate::http::Header;
use crate::http::head::Head;

const SECOND: u64 = 10_000_000;
/// 2015 年の FILETIME の辺り。
const NOW: u64 = 130_650_000_000_000_000;

fn head(status: u16, headers: &[(&str, &str)]) -> Head {
    let headers = headers.iter().map(|&(name, value)| Header { name: name.into(), value: value.into() }).collect();
    Head { version: b"HTTP/1.1".to_vec(), status, reason: b"OK".to_vec(), headers }
}

fn owner(number: u32) -> ProcessId {
    ProcessId::saved(number, NonZeroU32::MIN, InstanceId::new(1))
}

fn asker(process: u32, now: u64) -> Asker {
    Asker { process: owner(process), now }
}

fn kept(headers: &[(&str, &str)]) -> Cache {
    let mut cache = Cache::default();
    cache.keep(b"u".to_vec(), Stored::new(&head(200, headers), asker(1, NOW)), b"body".to_vec());
    cache
}

fn names(head: &Head) -> Vec<Vec<u8>> {
    head.headers.iter().map(|header| header.name.to_ascii_lowercase()).collect()
}

/// 覚える返事に出るヘッダー。
fn any_header() -> impl Strategy<Value = (&'static str, &'static str)> {
    prop::sample::select(vec![
        ("Server", "s"), ("Accept-Ranges", "bytes"), ("Cache-Control", "max-age=60"), ("Cache-Control", "no-cache"), ("Cache-Control", "no-store"),
        ("Connection", "close"), ("Set-Cookie", "a=1"), ("Via", "x"), ("Date", "Mon, 05 Jan 2015 00:00:00 GMT"), ("Age", "5"),
        ("Expires", "Fri, 01 Jan 2100 00:00:00 GMT"), ("Last-Modified", "Mon, 05 Jan 2015 00:00:00 GMT"), ("ETag", "\"e\""), ("Vary", "*"),
        ("Content-Type", "t/a"), ("X-A", "1"), ("Location", "/x"),
    ])
}

proptest! {
    #[test]
    fn an_entry_is_served_only_while_fresh(most in 1u64..100_000, later in 0u64..200_000) {
        let text = format!("max-age={most}");
        let cache = kept(&[("Cache-Control", &text)]);
        let answer = cache.look(b"u", Policy::Usual, asker(2, NOW.saturating_add(later.saturating_mul(SECOND))));
        prop_assert_eq!(matches!(answer, Lookup::Serve(_, ref body) if body == b"body"), later < most);
        let never = Life::Never.expiry(NOW);
        prop_assert!(never.is_some_and(|until| until < NOW));
    }

    #[test]
    fn only_never_asks_the_server(headers in prop::collection::vec(any_header(), 0..6), later in any::<u32>()) {
        let cache = kept(&headers);
        let asked = asker(3, NOW.saturating_add(u64::from(later).saturating_mul(SECOND)));
        let held = cache.look(b"u", Policy::Only, asked);
        let missing = cache.look(b"v", Policy::Only, asked);
        prop_assert!(matches!(held, Lookup::Serve(..)));
        prop_assert_eq!(missing, Lookup::Miss);
        for policy in [Policy::Usual, Policy::Resynchronize, Policy::Hyperlink] {
            let absent = cache.look(b"v", policy, asked);
            prop_assert_eq!(absent, Lookup::Fetch);
        }
    }

    #[test]
    fn the_strongest_statement_wins(headers in prop::collection::vec(any_header(), 0..8)) {
        let life = Life::of(&head(200, &headers), NOW);
        let says = |name: &str, value: &str| headers.contains(&(name, value));
        if says("Cache-Control", "no-cache") {
            prop_assert_eq!(life, Life::Never);
        } else if says("Cache-Control", "max-age=60") {
            let timed = matches!(life, Life::Seconds { most: 60, .. });
            prop_assert!(timed);
        } else if says("Expires", "Fri, 01 Jan 2100 00:00:00 GMT") {
            prop_assert!(matches!(life, Life::At(_)));
        } else if says("Last-Modified", "Mon, 05 Jan 2015 00:00:00 GMT") {
            prop_assert!(matches!(life, Life::Heuristic(_)));
        } else {
            prop_assert_eq!(life, Life::Session);
        }
    }

    #[test]
    fn a_shown_head_has_no_dropped_headers(headers in prop::collection::vec(any_header(), 0..8)) {
        let cache = kept(&headers);
        let Lookup::Serve(shown, _) = cache.look(b"u", Policy::Only, asker(1, NOW)) else { return Err(TestCaseError::fail("missing")) };
        for name in names(&shown) {
            let dropped = ["server", "accept-ranges", "cache-control", "connection", "set-cookie", "via", "date", "age"];
            prop_assert!(!dropped.iter().any(|dropped| dropped.as_bytes() == name));
        }
    }

    #[test]
    fn a_not_modified_answer_keeps_the_body(before in prop::collection::vec(any_header(), 0..6), after in prop::collection::vec(any_header(), 0..6)) {
        let mut cache = kept(&before);
        let answer = head(304, &after);
        let renewed = cache.renew(b"u", &answer, asker(2, NOW.saturating_add(SECOND)));
        let Some((shown, body)) = renewed else { return Err(TestCaseError::fail("missing")) };
        prop_assert_eq!(body, b"body".to_vec());
        let tags = |head: &[(&str, &str)]| head.iter().filter(|header| header.0 == "ETag").count();
        prop_assert_eq!(names(&shown).iter().filter(|name| *name == b"etag").count(), tags(&before));
        if after.iter().any(|header| header.0 == "X-A") {
            prop_assert!(names(&shown).iter().any(|name| name == b"x-a"));
        }
        let silent = head(304, &[]);
        let same = Life::Never.renewed(&silent, NOW);
        prop_assert_eq!(same, Life::Never);
        let gone = cache.renew(b"v", &answer, asker(2, NOW));
        prop_assert!(gone.is_none());
    }

    #[test]
    fn only_some_statuses_drop_the_entry(status in 100u16..600) {
        let mut cache = kept(&[]);
        cache.answered(b"u", status);
        let left = cache.look(b"u", Policy::Only, asker(1, NOW));
        prop_assert_eq!(left == Lookup::Miss, matches!(status, 200 | 404 | 410));
        cache.forget(b"u");
        let forgotten = cache.look(b"u", Policy::Only, asker(1, NOW));
        prop_assert_eq!(forgotten, Lookup::Miss);
    }

    #[test]
    fn only_plain_successes_are_storable(status in 100u16..600, headers in prop::collection::vec(any_header(), 0..4)) {
        let answer = head(status, &headers);
        let can = storable(&answer);
        let refused = headers.contains(&("Cache-Control", "no-store")) || headers.contains(&("Vary", "*"));
        prop_assert_eq!(can, status == 200 && !refused);
        let forbidden = uncacheable(&answer);
        prop_assert_eq!(forbidden, status == 206 || headers.contains(&("Cache-Control", "no-store")));
    }

    #[test]
    fn only_silent_temporary_moves_are_unwritten(status in 300u16..310, headers in prop::collection::vec(any_header(), 0..4)) {
        let silent = !["Cache-Control", "Expires"].iter().any(|name| headers.iter().any(|header| header.0 == *name && header.1 != "no-store"));
        let answer = passing(&head(status, &headers), NOW);
        prop_assert_eq!(answer, matches!(status, 302 | 303 | 307) && silent);
    }

    #[test]
    fn a_session_entry_goes_stale_with_its_process(process in 1u32..100) {
        let mut cache = Cache::default();
        cache.keep(b"u".to_vec(), Stored::new(&head(200, &[]), asker(process, NOW)), Vec::new());
        let before = cache.look(b"u", Policy::Usual, asker(process, NOW.saturating_add(SECOND)));
        prop_assert!(matches!(before, Lookup::Serve(..)));
        cache.ended(owner(process));
        let after = cache.look(b"u", Policy::Usual, asker(process, NOW.saturating_add(SECOND)));
        prop_assert_eq!(after, Lookup::Fetch);
    }

    #[test]
    fn a_stamp_reads_back(seconds in 0u64..3_000_000_000) {
        let time = NOW.saturating_add(seconds.saturating_mul(SECOND));
        let text = stamp(time);
        let text = String::from_utf8_lossy(&text).into_owned();
        let life = Life::of(&head(200, &[("Expires", &text)]), NOW);
        prop_assert_eq!(life, Life::At(time));
    }
}
