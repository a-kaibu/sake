//! 描く先の答えの性質。比べる相手は PIXELFORMATDESCRIPTOR のバイト (形式の描ける先と色のビット数) と、小さな記録。

use crate::surface::Described;
use sake_ordered::BTreeMap;

use proptest::prelude::*;

use super::{Aim, Answer, DcHandle, Refused, Seen, Target, Unmeasured, WindowHandle, choose, describe};
use crate::format::{COUNT, Wanted};

fn target() -> impl Strategy<Value = Target> {
    prop_oneof![(0..3u32).prop_map(|handle| Target::Window(WindowHandle(handle))), (0..3u32).prop_map(|handle| Target::Memory(DcHandle(handle))), Just(Target::Screen)]
}

fn aim() -> impl Strategy<Value = Aim> {
    let depth = prop_oneof![Just(1u32), Just(4), Just(8), Just(16), Just(24), Just(32)];
    prop_oneof![
        6 => (target(), depth).prop_map(|(target, depth)| Aim::Live { target, depth, size: sake_geom::Size { width: 4, height: 4 } }),
        1 => Just(Aim::Ended),
        1 => Just(Aim::NotDc),
    ]
}

/// 番号は、表の中と、その前後と、端。
fn index() -> impl Strategy<Value = u32> {
    prop_oneof![1..=COUNT, 0..=COUNT + 2, Just(u32::MAX)]
}

fn size() -> impl Strategy<Value = u32> {
    prop_oneof![Just(0), 1..40u32, Just(40), 40..100u32, Just(u32::MAX)]
}

#[derive(Clone, Debug)]
enum Call {
    Describe(Aim, u32, u32, bool),
    Choose(Aim, u32, u8),
    Set(Aim, u32),
}

fn call() -> impl Strategy<Value = Call> {
    prop_oneof![
        (aim(), index(), size(), any::<bool>()).prop_map(|(aim, index, size, out)| Call::Describe(aim, index, size, out)),
        (aim(), any::<u32>(), any::<u8>()).prop_map(|(aim, flags, color)| Call::Choose(aim, flags, color)),
        (aim(), index()).prop_map(|(aim, index)| Call::Set(aim, index)),
    ]
}

/// 形式 `number` を描く先 `target` に選べるか。実機の記録の並び (PIXELFORMATDESCRIPTOR) の旗と色のビット数で読む。
fn accepts(number: u32, target: Target, depth: u32) -> bool {
    let mut listed = true;
    let aim: Aim = Aim::Live { target: Target::Screen, depth: 32, size: sake_geom::Size { width: 1, height: 1 } };
    let Some(bytes) = describe(&mut listed, &aim, Described { index: number, size: 40, list: crate::format::List::Generic }, true).1 else { return false };
    let flags = u32::from_le_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]);
    match target {
        Target::Window(_) | Target::Screen => flags & 0x4 != 0,
        Target::Memory(_) => flags & 0x8 != 0 && u32::from(bytes[9]) == depth,
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 形式は描く先に一度だけ決まり、その後は変わらない。並びを使った成功で ERROR_INVALID_PARAMETER を残すのは、初めの一度だけ。
    #[test]
    fn formats_are_settled_once_and_the_first_listing_is_reported(calls in prop::collection::vec(call(), 0..40)) {
        let (mut listed, mut chosen) = (false, BTreeMap::new());
        let mut reports = 0u32;
        let mut used = false;
        for call in calls {
            match call {
                Call::Describe(aim, index, size, out) => {
                    let (answer, bytes) = describe(&mut listed, &aim, Described { index, size, list: crate::format::List::Generic }, out);
                    let live = matches!(aim, Aim::Live { .. });
                    prop_assert_eq!(bytes.is_some(), live && out && (1..=COUNT).contains(&index) && size >= 40);
                    reports = reports.saturating_add(u32::from(answer.value != 0 && answer.error.is_some()));
                    prop_assert!(answer.value != 0 || answer.error.is_some());
                    prop_assert!(answer.value == 0 || !used || answer.error.is_none());
                    used |= live;
                }
                Call::Choose(aim, flags, color) => {
                    let wanted = Wanted { flags, pixel_type: 0, color, alpha: 0, accum: 0, depth: 0, stencil: 0 };
                    match choose(&mut listed, &aim, (wanted, crate::format::List::Generic)) {
                        Ok(answer) if aim == Aim::NotDc => prop_assert_eq!(answer, Answer::fail(Refused::InvalidHandle)),
                        Ok(answer) => {
                            prop_assert!((1..=COUNT).contains(&answer.value));
                            reports = reports.saturating_add(u32::from(answer.error.is_some()));
                            prop_assert!(!used || answer.error.is_none());
                            used = true;
                        }
                        Err(refused) => prop_assert_eq!((refused, aim), (Unmeasured::EndedDc, Aim::Ended)),
                    }
                }
                Call::Set(aim, index) => {
                    let (target, depth) = match aim {
                        Aim::Live { target, depth, .. } => (target, depth),
                        Aim::Ended => {
                            prop_assert_eq!(Seen::Ended.settle((index, crate::format::List::Generic), None), Err(Unmeasured::EndedDc));
                            continue;
                        }
                        Aim::NotDc => {
                            prop_assert_eq!(Seen::NotDc.settle((index, crate::format::List::Generic), None), Ok((Answer::fail(Refused::InvalidHandle), None)));
                            continue;
                        }
                    };
                    let before = chosen.get(&target).copied();
                    let seen = Seen::Live { target, depth, chosen: before, linked: false };
                    let (answer, settled) = seen.settle((index, crate::format::List::Generic), None).map_err(|refused| TestCaseError::fail(format!("{refused:?}")))?;
                    let wanted = match before {
                        Some(number) => number.get() == index,
                        None => accepts(index, target, depth),
                    };
                    prop_assert_eq!(answer.value == 1, wanted, "{:?} {} {:?}", target, index, answer);
                    if let Some((held, number)) = settled {
                        prop_assert_eq!((before, held, number.get(), answer.value), (None, target, index, 1));
                        chosen.insert(held, number);
                    } else {
                        prop_assert!(before.is_some() || answer.value == 0);
                    }
                }
            }
        }
        prop_assert!(reports <= 1);
    }

    /// 面の入れ替えの三つの関数は、主の面のビットと形式の有り無しで同じ答えに落ちる。
    #[test]
    fn swaps_agree_with_each_other(target in target(), number in proptest::option::of(1..=COUNT), linked: bool, planes: u32) {
        let chosen = number.and_then(crate::format::Number::new);
        let seen = Seen::Live { target, depth: 32, chosen, linked };
        let main = planes & 1 != 0;
        let memory = matches!(target, Target::Memory(_));
        let layers = seen.swap_layers(planes);
        let one = seen.swap_one(planes);
        prop_assert_eq!(one, if memory { seen.swap() } else { layers });
        if chosen.is_some() && !main {
            prop_assert_eq!(layers, Some(Answer::quiet(1)));
        }
        if chosen.is_some() && main {
            prop_assert_eq!(layers, seen.swap());
        }
        if seen.turned(planes).is_some() {
            prop_assert!(main && !memory);
            prop_assert_eq!((seen.swap(), layers), (Some(Answer::quiet(1)), Some(Answer::quiet(1))));
        }
    }
}

/// 乱数の入力で性質を確かめる。
mod random {
    use proptest::prelude::*;

    use crate::surface::{Refused, listing_error};

    proptest! {
        #[test]
        fn only_unlisted_formats_are_refused(listed in any::<bool>()) {
            prop_assert_eq!(listing_error(listed), (!listed).then_some(Refused::InvalidParameter));
        }
    }
}
