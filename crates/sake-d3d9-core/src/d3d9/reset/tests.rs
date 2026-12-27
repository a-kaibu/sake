//! Reset の規則の試験。拒む設定は、実機の記録 (guest/d3d9reset.golden) で一語ずつ変えた設定と組を並べた表と比べる。

use crate::d3d9::reset::Passed;
use super::{Held, REFUSED, REFUSED_OTHERS, RUNS, WhileLost, ZERO, clears_last_error, cooperative_level, failed_words, refuses, used_interval_one, while_lost};
use crate::common::{D3D_OK, INVALIDCALL};
use proptest::prelude::{Just, Strategy, any, prop_assert, prop_assert_eq, prop_oneof, proptest};

/// 記録の Reset が通る設定。
const PLAIN: [u32; 14] = [0, 0, 0, 1, 0, 0, 3, 7, 1, 0, 80, 0, 0, 0];

/// `PLAIN` の語 `at` を `value` にする。
fn changed(at: usize, value: u32) -> [u32; 14] {
    let mut words = PLAIN;
    words[at] = value;
    words
}

#[test]
fn every_measured_change_answers_as_windows_did() {
    let accepted = [(2, 21), (2, 22), (3, 0), (6, 1), (6, 2), (7, 0), (10, 22), (11, 1), (11, 4), (11, 16), (13, 1), (13, 0x8000_0000)];
    let refused = [(2, 26), (2, 0x7FFF_FFFF), (3, 2), (3, 4), (4, 1), (4, 2), (5, 1), (6, 0), (6, 4), (6, 5), (11, 2), (11, 8), (12, 60), (13, 2), (13, 4), (13, 8), (13, 3)];
    assert!(!refuses(&PLAIN));
    for (at, value) in accepted {
        assert!(!refuses(&changed(at, value)), "{at} {value:#x}");
    }
    for (at, value) in refused {
        assert!(refuses(&changed(at, value)), "{at} {value:#x}");
    }
}

#[test]
fn every_measured_pair_of_backs_and_swap_answers_as_windows_did() {
    let combined = [(1, 0, 1, false), (2, 0, 1, false), (3, 0, 1, false), (4, 0, 1, true), (2, 0, 2, false), (3, 0, 2, false), (4, 0, 2, true), (1, 2, 1, false), (1, 4, 1, false), (2, 2, 1, false), (1, 2, 2, true)];
    for (count, samples, swap, refused) in combined {
        let mut words = PLAIN;
        (words[3], words[4], words[6]) = (count, samples, swap);
        assert_eq!(refuses(&words), refused, "{count} {samples} {swap}");
    }
}

#[test]
fn only_a_held_default_object_or_device_surface_or_tracker_blocks() {
    for blocking in [Held::DeviceSurface, Held::Resource { default_pool: true }, Held::AdditionalChain, Held::StateBlock, Held::Query] {
        assert!(blocking.blocks_reset(), "{blocking:?}");
    }
    for passing in [Held::Resource { default_pool: false }, Held::ImplicitChain, Held::Shader, Held::Declaration] {
        assert!(!passing.blocks_reset(), "{passing:?}");
    }
}

#[test]
fn a_lost_device_asks_for_a_reset() {
    assert_eq!(cooperative_level(true), 0x8876_0869);
    assert_eq!(cooperative_level(false), D3D_OK);
}

#[test]
fn every_method_is_in_one_table() {
    let listed: Vec<&str> = [&ZERO[..], &RUNS, &REFUSED, &REFUSED_OTHERS].concat();
    for (at, name) in listed.iter().enumerate() {
        assert!(!listed[..at].contains(name), "{name}");
    }
    for name in ZERO {
        assert_eq!(while_lost(name), Some(WhileLost::Answers(D3D_OK)));
    }
    for name in RUNS {
        assert_eq!(while_lost(name), Some(WhileLost::Runs));
    }
    for name in REFUSED.iter().chain(&REFUSED_OTHERS) {
        assert_eq!(while_lost(name), Some(WhileLost::Answers(INVALIDCALL)), "{name}");
    }
}

/// 装置の作ったオブジェクト。
fn held() -> impl Strategy<Value = Held> {
    prop_oneof![
        Just(Held::DeviceSurface),
        any::<bool>().prop_map(|default_pool| Held::Resource { default_pool }),
        Just(Held::ImplicitChain),
        Just(Held::AdditionalChain),
        Just(Held::StateBlock),
        Just(Held::Query),
        Just(Held::Shader),
        Just(Held::Declaration),
    ]
}

proptest! {
    /// 全画面の設定はここでは拒まない。
    #[test]
    fn a_full_screen_request_is_left_to_the_caller(mut words in any::<[u32; 14]>()) {
        words[8] = 0;
        prop_assert!(!refuses(&words));
    }

    /// 装置は、据えたままのもののせいか設定のせいで Reset に失敗した時だけ失われ、放すべきものを放した良い設定の Reset で戻る。
    #[test]
    fn a_device_comes_back_once_its_objects_are_released(tries in proptest::collection::vec((proptest::collection::vec(held(), 0..5), any::<[bool; 2]>()), 1..8)) {
        for (mut objects, [good, releases]) in tries {
            if releases {
                objects.retain(|object| !object.blocks_reset());
                let kept = objects.iter().all(|object| matches!(object, Held::Resource { default_pool: false } | Held::ImplicitChain | Held::Shader | Held::Declaration));
                prop_assert!(kept);
            }
            let words = if good { PLAIN } else { changed(6, 0) };
            let lost = objects.iter().any(|object| object.blocks_reset()) || refuses(&words);
            prop_assert_eq!(cooperative_level(lost) == D3D_OK, !lost);
            prop_assert!(lost || good);
            prop_assert!(!(good && releases) || cooperative_level(lost) == D3D_OK);
        }
    }

    /// 大きさ・窓・深度の形式は、拒むかどうかに依らない。
    #[test]
    fn size_window_and_depth_format_never_matter(words in any::<[u32; 14]>(), other in any::<[u32; 4]>()) {
        let mut moved = words;
        [moved[0], moved[1], moved[7], moved[10]] = other;
        prop_assert_eq!(refuses(&moved), refuses(&words));
    }

    #[test]
    fn a_failed_reset_fills_only_an_empty_format(words in any::<[u32; 14]>(), display in any::<u32>()) {
        let written = failed_words(words, display);
        prop_assert_eq!(written[2], if words[2] == 0 { display } else { words[2] });
        let mut restored = written;
        restored[2] = words[2];
        prop_assert_eq!(restored, words);
    }

    /// 間隔の並びに沿って Reset すると、失われていない装置の最後のエラーは、初めて間隔 1 にする一度だけ 0 になる。
    #[test]
    fn the_last_error_is_cleared_once_on_the_way_to_interval_one(intervals in proptest::collection::vec(0..3u32, 0..20), created in 0..3u32) {
        let mut used = used_interval_one(false, created);
        let mut cleared = Vec::new();
        for interval in &intervals {
            let restored = clears_last_error(Passed { was_lost: true, used, interval: *interval });
            prop_assert!(restored);
            if clears_last_error(Passed { was_lost: false, used, interval: *interval }) {
                cleared.push(*interval);
            }
            used = used_interval_one(used, *interval);
        }
        let once: &[u32] = if created != 1 && intervals.contains(&1) { &[1] } else { &[] };
        prop_assert_eq!(cleared.as_slice(), once);
    }

    #[test]
    fn add_ref_and_release_always_run(interface in "[A-Za-z0-9]{1,30}") {
        prop_assert_eq!(while_lost(&format!("{interface}::AddRef")), Some(WhileLost::Runs));
        prop_assert_eq!(while_lost(&format!("{interface}::Release")), Some(WhileLost::Runs));
        prop_assert_eq!(while_lost(&format!("{interface}::Unmeasured")), None);
    }
}
