use kome::{InstanceId, ThreadId};
use proptest::prelude::*;
use sake_user32_core::send::Windows;
use sake_winapi::args::{Flags, Hwnd};
use sake_winapi::error::WinError;
use sake_winapi::step::{Answer, Halt};

use super::{Notifying, Registrations, register, unregister};

fn thread(number: u32) -> ThreadId {
    ThreadId::saved(number, core::num::NonZeroU32::MIN, InstanceId::new(1))
}

/// ハンドル 1 は呼んだスレッド、2 は他のスレッドのウィンドウ。
struct Owned;

impl Windows for Owned {
    fn thread_of(&self, hwnd: Hwnd) -> Option<ThreadId> {
        match hwnd.0 {
            1 => Some(thread(1)),
            2 => Some(thread(2)),
            _ => None,
        }
    }
}

fn state(registrations: &mut Registrations) -> Notifying<'_> {
    Notifying { registrations, windows: &Owned, thread: thread(1) }
}

proptest! {
    #[test]
    fn registering_and_leaving_count(steps in prop::collection::vec((any::<bool>(), 0u32..4, 0u32..3), 0..24)) {
        let mut registrations = Registrations::default();
        // (外し切っていない数, 登録した範囲, 両方を登録してから外したか)
        let (mut count, mut scopes, mut mixed) = (0u32, [false; 2], false);
        for (adding, window, flags) in steps {
            let hwnd = Hwnd(window);
            let refused = |answer: Answer| answer == Answer::fail(WinError::INVALID_PARAMETER, 0);
            if adding {
                let answer = register(state(&mut registrations), (hwnd, Flags(flags)));
                if flags > 1 || window == 0 || window == 3 {
                    prop_assert!(answer.is_ok_and(refused));
                } else if window == 2 || mixed {
                    prop_assert!(matches!(answer, Err(Halt::Refused(_))));
                } else {
                    let slot = usize::from(flags == 1);
                    let fresh = !scopes.get(slot).is_some_and(|&held| held);
                    if let Some(held) = scopes.get_mut(slot) {
                        *held = true;
                    }
                    count = count.saturating_add(1);
                    prop_assert_eq!(answer, Ok(if fresh { Answer::fail(WinError::SUCCESS, 1) } else { Answer::new(1) }));
                }
            } else {
                let answer = unregister(state(&mut registrations), (hwnd,));
                if window == 0 || window == 3 {
                    prop_assert!(answer.is_ok_and(refused));
                } else if window == 2 {
                    prop_assert!(matches!(answer, Err(Halt::Refused(_))));
                } else if count == 0 {
                    prop_assert_eq!(answer, Ok(Answer::fail(WinError::FILE_NOT_FOUND, 0)));
                } else {
                    count = count.saturating_sub(1);
                    mixed |= scopes == [true, true];
                    if count == 0 {
                        (scopes, mixed) = ([false; 2], false);
                    }
                    prop_assert_eq!(answer, Ok(Answer::new(1)));
                }
            }
        }
    }
}
