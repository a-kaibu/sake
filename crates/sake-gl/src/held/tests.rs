//! 文脈の表の性質。どんな順に呼んでも、表と組が食い違わないこと。

use crate::frame::Dims;
use proptest::prelude::*;

use super::{ContextHandle, Contexts, Groups, copy, create, delete, share};
use crate::enable::Mask;
use crate::format::Number;
use crate::surface::{Refused, Usage, Unmeasured};

#[derive(Clone, Copy, Debug)]
enum Call {
    Create(u32),
    Current(u32, u32),
    Delete(u32),
    Copy(u32, u32),
    Share(u32, u32),
}

fn call() -> impl Strategy<Value = Call> {
    let handle = || 0..8u32;
    prop_oneof![
        3 => (1..=4u32).prop_map(Call::Create),
        3 => (handle(), 1..16u32).prop_map(|(handle, size)| Call::Current(handle, size)),
        2 => handle().prop_map(Call::Delete),
        1 => (handle(), handle()).prop_map(|(from, to)| Call::Copy(from, to)),
        2 => (handle(), handle()).prop_map(|(from, to)| Call::Share(from, to)),
    ]
}

fn number(number: u32) -> Number {
    Number::new(number).unwrap_or_else(|| panic!("形式 {number} は無い"))
}

fn run(contexts: &mut Contexts, groups: &mut Groups, next: &mut u32, call: Call) {
    match call {
        Call::Create(format) => {
            create(contexts, next, number(format), false);
        }
        Call::Current(handle, size) => {
            if let Some(held) = contexts.get_mut(&ContextHandle(handle)) {
                held.make_current(Dims { width: size, height: size });
                if let Some((_, group)) = held.state() {
                    groups.entry(group).or_default();
                }
            }
        }
        Call::Delete(handle) => {
            let handle = ContextHandle(handle);
            let known = contexts.contains_key(&handle);
            let answer = delete(contexts, groups, handle, Usage::Free);
            assert_eq!((answer.value == 1, answer.error), (known, (!known).then_some(Refused::InvalidHandle)));
            assert!(!contexts.contains_key(&handle));
        }
        Call::Copy(from, to) => {
            let (from, to) = (ContextHandle(from), ContextHandle(to));
            let used = contexts.get_mut(&from).is_some_and(|held| held.state().is_some());
            assert_eq!(copy(contexts, from, to, Mask(0x000f_ffff)).is_ok(), used);
        }
        Call::Share(from, to) => {
            let (from, to) = (ContextHandle(from), ContextHandle(to));
            let before = contexts.get(&to).map(|held| held.group);
            match share(contexts, groups, from, to) {
                Ok(answer) if answer.value == 1 => {
                    assert_eq!(contexts.get(&to).map(|held| held.group), contexts.get(&from).map(|held| held.group));
                }
                Ok(_) => assert_eq!(contexts.get(&to).map(|held| held.group), before),
                Err(unmeasured) => assert_eq!((unmeasured, from), (Unmeasured::ShareWithItself, to)),
            }
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn random_calls_keep_the_table(calls in proptest::collection::vec(call(), 0..40)) {
        let (mut contexts, mut groups, mut next) = (Contexts::new(), Groups::new(), 0);
        for call in calls {
            run(&mut contexts, &mut groups, &mut next, call);
            // 配ったハンドルは二度と配らない。
            prop_assert!(contexts.keys().all(|handle| handle.0 < next));
            // 共にするものは、文脈の残っている組のものだけ。
            prop_assert!(groups.keys().all(|group| contexts.values().any(|held| held.group == *group)));
        }
    }

    #[test]
    fn created_contexts_are_alone(formats in proptest::collection::vec((1..=4u32, any::<bool>()), 1..8), first: u32) {
        let (mut contexts, mut next) = (Contexts::new(), first);
        for (format, memory) in formats {
            let before = next;
            let Some(handle) = create(&mut contexts, &mut next, number(format), memory) else {
                prop_assert_eq!((before, next), (u32::MAX, u32::MAX));
                continue;
            };
            let held = contexts.get(&handle).ok_or_else(|| TestCaseError::fail("表に無い"))?;
            prop_assert_eq!((handle.0, held.group, held.format(), held.memory(), held.state.is_none()), (before, handle, number(format), memory, true));
        }
    }

    #[test]
    fn copies_are_placed_when_first_made_current(source in 1..16u32, width in 1..64u32, height in 1..64u32) {
        let (mut contexts, mut next) = (Contexts::new(), 1);
        let handles = [(); 2].map(|()| create(&mut contexts, &mut next, number(1), false));
        let [Some(from), Some(to)] = handles else { return Err(TestCaseError::fail("作れない")) };
        prop_assert!(copy(&mut contexts, from, to, Mask(0x000f_ffff)).is_err());
        if let Some(held) = contexts.get_mut(&from) {
            held.make_current(Dims { width: source, height: source });
        }
        prop_assert!(copy(&mut contexts, from, to, Mask(0x000f_ffff)).is_ok());
        let held = contexts.get_mut(&to).ok_or_else(|| TestCaseError::fail("写し先が無い"))?;
        held.make_current(Dims { width, height });
        let area = held.state().map(|(context, _)| (context.groups.viewport.area.width, context.groups.viewport.area.height));
        prop_assert_eq!(area, Some((width, height)));
    }
}
