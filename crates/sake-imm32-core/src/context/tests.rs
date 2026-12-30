//! 入力文脈の番号と付け替えの性質。比べる相手は小さな模型 (スレッドごとの番号の表と、ウィンドウの付け替えの表)。

use proptest::prelude::*;
use sake_kernel32_core::codepage::CodePage;
use sake_winapi::args::{Himc, Hwnd};
use sake_winapi::error::WinError;
use sake_winapi::step::{Answer, Halt};

use super::{FIRST_CONTEXT, imm_associate_context, imm_get_context, imm_release_context};
use crate::Imm32Case;
use crate::window::fake::{OWN, World};

/// 拒みの答え。
fn refused(case: Imm32Case) -> Result<Answer, Halt> {
    Err(Halt::Refused(case.into()))
}

/// 一つの呼び出し。
#[derive(Clone, Copy, Debug)]
enum Call {
    Get(u32),
    Release(u32, u32),
    Associate(u32, u32),
}

/// ウィンドウ (NULL、自分の 2 つ、他のスレッドの、無い) と入力文脈 (NULL、既定、他) の混ざる呼び出し。
fn call() -> impl Strategy<Value = Call> {
    let hwnd = prop_oneof![Just(0), Just(2), Just(4), Just(6), Just(8)];
    let context = prop_oneof![Just(0), Just(FIRST_CONTEXT), Just(FIRST_CONTEXT.saturating_add(1)), any::<u32>()];
    prop_oneof![hwnd.clone().prop_map(Call::Get), (hwnd.clone(), context.clone()).prop_map(|(w, c)| Call::Release(w, c)), (hwnd, context).prop_map(|(w, c)| Call::Associate(w, c))]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 任意の呼び出しの列で、答えは「外したウィンドウを覚える」だけの模型と同じになる。
    #[test]
    fn calls_answer_like_a_table_of_detached_windows(calls in prop::collection::vec(call(), 0..40)) {
        let mut world = World::new();
        let mut detached = [false; 2];
        for call in calls {
            let (hwnd, got) = match call {
                Call::Get(w) => (w, imm_get_context(world.imm(CodePage::Western), (Hwnd(w),))),
                Call::Release(w, c) => (w, imm_release_context(world.imm(CodePage::Western), (Hwnd(w), Himc(c)))),
                Call::Associate(w, c) => (w, imm_associate_context(world.imm(CodePage::Western), (Hwnd(w), Himc(c)))),
            };
            if let Call::Associate(0, c) = call {
                let expected = if c == 0 { Ok(Answer::new(0)) } else { refused(Imm32Case::UnmeasuredNullWindow) };
                prop_assert_eq!(got, expected);
                continue;
            }
            let slot = match hwnd {
                2 => 0,
                4 => 1,
                6 => {
                    prop_assert_eq!(got, refused(Imm32Case::OtherThreadsWindow));
                    continue;
                }
                _ => {
                    prop_assert_eq!(got, refused(Imm32Case::MissingWindow));
                    continue;
                }
            };
            let current = if detached[slot] { 0 } else { FIRST_CONTEXT };
            let expected = match call {
                Call::Get(_) => Ok(Answer::new(current)),
                Call::Release(_, c) if c == FIRST_CONTEXT => Ok(Answer::new(1)),
                Call::Release(..) => refused(Imm32Case::UnknownContext),
                Call::Associate(_, c) if c != 0 && c != FIRST_CONTEXT => refused(Imm32Case::UnknownContext),
                Call::Associate(_, c) if c == current => Ok(Answer::new(current)),
                Call::Associate(_, c) => {
                    detached[slot] = c == 0;
                    Ok(Answer::fail(WinError::SUCCESS, current))
                }
            };
            prop_assert_eq!(got, expected);
        }
    }

    /// 既定の入力文脈の番号は、作った順に [`FIRST_CONTEXT`] から増え、同じスレッドは同じ番号で、尽きれば何も書かずに拒む。
    #[test]
    fn default_contexts_count_up(made in prop_oneof![0u32..8, (u32::MAX.saturating_sub(FIRST_CONTEXT).saturating_sub(2))..=(u32::MAX.saturating_sub(FIRST_CONTEXT).saturating_add(2)), any::<u32>()]) {
        let mut world = World::new();
        world.contexts.made = made;
        let wide = u64::from(FIRST_CONTEXT).saturating_add(u64::from(made));
        let got = world.contexts.default_of(OWN);
        if let Ok(number) = u32::try_from(wide) {
            prop_assert_eq!(got, Ok(number));
            prop_assert_eq!(world.contexts.default_of(OWN), got);
            prop_assert_eq!(Some(world.contexts.made), made.checked_add(1));
        } else {
            prop_assert_eq!(got, Err(Imm32Case::ContextsRunOut));
            prop_assert_eq!(world.contexts.made, made);
            prop_assert_eq!(world.contexts.existing(OWN), None);
        }
    }
}
