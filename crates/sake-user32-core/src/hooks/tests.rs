//! フックの表の性質。

use kome::ThreadId;
use proptest::prelude::*;
use sake_kernel32_core::handles::ThreadIds;
use sake_winapi::args::{Hinstance, HookHandle, Number, ThreadNumber};
use sake_winapi::portable::{CodeAt, MessageLparam, MessageWparam, Portable};
use sake_winapi::step::{Operation, Step};
use sake_winapi::word::Word;

use super::{CallNextHook, Hook, Hooking, Hooks, Kind, next_code, set_windows_hook_ex, unhook_windows_hook_ex};
use crate::testing::{numbered_thread, thread_of};

struct One;

impl ThreadIds for One {
    fn thread_with_id(&self, id: u32) -> Option<ThreadId> {
        numbered_thread(id)
    }
}

fn hooking(hooks: &mut Hooks, foreign: bool) -> Hooking<'_> {
    Hooking { hooks, ids: &One, foreign, thread: thread_of(1) }
}

proptest! {
    #[test]
    fn the_latest_hook_of_a_thread_comes_first(threads in proptest::collection::vec(1u32..3, 0..8)) {
        let mut hooks = Hooks::default();
        let mut handles = Vec::new();
        for (function, thread) in (0u32..).zip(&threads) {
            let handle = hooks.install(Hook { thread: thread_of(*thread), kind: Kind::Fetched, function });
            prop_assert!(handle.is_some_and(|handle| handles.iter().all(|before| *before < handle)));
            handles.extend(handle);
        }
        let expected = threads.iter().rposition(|thread| *thread == 1).and_then(|at| handles.get(at).copied());
        prop_assert_eq!(hooks.latest((thread_of(1), Kind::Fetched), None).map(|(handle, _)| handle), expected);
    }

    #[test]
    fn the_next_hook_is_the_one_installed_before(count in 0u32..5) {
        let mut hooks = Hooks::default();
        for function in 0..count {
            let installed = hooks.install(Hook { thread: thread_of(1), kind: Kind::Fetched, function: function.wrapping_add(1) });
            prop_assert!(installed.is_some());
        }
        let args = (HookHandle(0), Number(0), MessageWparam(7), MessageLparam(9));
        let outside = CallNextHook::start(hooking(&mut hooks, false), args);
        prop_assert!(matches!(outside, Ok(Step::Done(answer)) if answer.value == 0));
        if let Some(found) = hooks.latest((thread_of(1), Kind::Fetched), None) {
            hooks.enter(thread_of(1), found);
            let step = CallNextHook::start(hooking(&mut hooks, false), args);
            let called = matches!(step, Ok(Step::Ask(ask, ())) if ask.function == count.wrapping_sub(1));
            prop_assert_eq!(called, count > 1);
            hooks.leave(thread_of(1));
            if called {
                hooks.leave(thread_of(1));
            }
            let after = CallNextHook::start(hooking(&mut hooks, false), args);
            prop_assert!(matches!(after, Ok(Step::Done(answer)) if answer.value == 0));
        }
    }

    #[test]
    fn only_a_message_hook_on_the_calling_thread_installs(kind in -3i32..18, function in 0u32..2, thread in 0u32..4, foreign in any::<bool>()) {
        let mut hooks = Hooks::default();
        let code = CodeAt::from_slot(u64::from(function), Word::Narrow);
        prop_assert!(code.is_ok());
        if let Ok(code) = code {
            let args = (Number(kind.cast_unsigned()), code, Hinstance(0), ThreadNumber(thread));
            let answer = set_windows_hook_ex(hooking(&mut hooks, foreign), args);
            let installed = matches!(answer, Ok(answer) if answer.value != 0);
            prop_assert_eq!(installed, (kind == 3 || kind == 4) && function != 0 && thread == 1);
            let found = if kind == 4 { Kind::Sent } else { Kind::Fetched };
            let handle = hooks.latest((thread_of(1), found), None).map(|(handle, _)| handle);
            let other = if kind == 4 { Kind::Fetched } else { Kind::Sent };
            prop_assert!(hooks.latest((thread_of(1), other), None).is_none());
            prop_assert_eq!(handle.is_some(), installed);
            let removed = unhook_windows_hook_ex(hooking(&mut hooks, foreign), (HookHandle(handle.unwrap_or(1)),));
            prop_assert!(matches!(removed, Ok(answer) if (answer.value == 1) == installed));
        }
    }

    #[test]
    fn the_next_code_keeps_the_low_word(code in any::<u32>()) {
        prop_assert_eq!(next_code(Number(code)), code & 0xFFFF);
    }
}
