//! 入力文脈の状態・知らせ・既定の IME のウィンドウの性質。

use proptest::prelude::*;
use sake_kernel32_core::codepage::CodePage;
use sake_winapi::args::{Bool32, Flags, Himc, Hwnd, Lresult};
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt, Operation, Step};

use super::notify::{ImmSetCompositionFontA, ImmSetConversionStatus, ImmSetOpenStatus, Notice, Telling, WM_IME_NOTIFY};
use super::{imm_get_conversion_status, imm_get_default_ime_wnd, imm_get_open_status};
use crate::Imm32Case;
use crate::context::{FIRST_CONTEXT, imm_get_context};
use crate::window::fake::World;

/// 性質の途中で止まった失敗。
fn stopped(halt: Halt) -> TestCaseError {
    TestCaseError::fail(format!("{halt:?}"))
}

/// 頼みの尽きるまで続け、送った番号と答えを返す。
fn drive<O: for<'a> Operation<State<'a> = crate::window::Imm<'a>, Ask = Notice, Next = Telling>>(world: &mut World, args: O::Args, page: CodePage) -> Result<(Vec<u32>, Answer), Halt> {
    let mut sent = Vec::new();
    let mut step: Step<Notice, Telling> = O::start(world.imm(page), args)?;
    loop {
        match step {
            Step::Done(answer) => return Ok((sent, answer)),
            Step::Ask(Notice(send), next) => {
                assert_eq!((send.hwnd, send.message), (Hwnd(2), WM_IME_NOTIFY));
                sent.push(send.wparam.0);
                step = O::resume(world.imm(page), next, Lresult(0))?;
            }
        }
    }
}

/// 呼んだスレッドの既定の入力文脈を作った世界。
fn opened() -> World {
    let mut world = World::new();
    assert!(imm_get_context(world.imm(CodePage::Japanese), (Hwnd(2),)).is_ok());
    world
}

/// 0・1・2 と任意の値。
fn value() -> impl Strategy<Value = u32> {
    prop_oneof![0u32..3, Just(8), Just(0x19), any::<u32>()]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 書いた状態はそのまま読め、変わった欄の番号だけを開け閉め・変換・文の順に知らせる。
    #[test]
    fn written_status_reads_back_and_notices_name_the_changes(writes in prop::collection::vec((value(), value(), value()), 1..12)) {
        let mut world = opened();
        let context = Himc(FIRST_CONTEXT);
        let (mut open, mut conversion, mut sentence) = (0, 0x19, 8);
        for (next_open, next_conversion, next_sentence) in writes {
            let (sent, answer) = drive::<ImmSetOpenStatus>(&mut world, (context, Bool32(next_open)), CodePage::Japanese).map_err(stopped)?;
            prop_assert_eq!(sent, if open == next_open { vec![] } else { vec![8] });
            prop_assert_eq!(answer, Answer::fail(WinError::SUCCESS, 1));
            open = next_open;
            let (sent, _) = drive::<ImmSetConversionStatus>(&mut world, (context, Flags(next_conversion), Flags(next_sentence)), CodePage::Japanese).map_err(stopped)?;
            let expected: Vec<u32> = [(conversion != next_conversion, 6), (sentence != next_sentence, 7)].into_iter().filter_map(|(changed, code)| changed.then_some(code)).collect();
            prop_assert_eq!(sent, expected);
            (conversion, sentence) = (next_conversion, next_sentence);
            let got = imm_get_open_status(world.imm(CodePage::Japanese), (context,));
            prop_assert_eq!(got, Ok(Answer::fail(WinError::SUCCESS, open)));
            world.memory.0.clear();
            let got = imm_get_conversion_status(world.imm(CodePage::Japanese), (context, Va::new(0x100), Va::new(0x200)));
            prop_assert_eq!(got, Ok(Answer::fail(WinError::SUCCESS, 1)));
            let written = vec![(Va::new(0x100), conversion.to_le_bytes().to_vec()), (Va::new(0x200), sentence.to_le_bytes().to_vec())];
            prop_assert_eq!(&world.memory.0, &written);
        }
    }

    /// NULL の入力文脈は読めば 0、書けば ERROR_INVALID_HANDLE で、知らせも状態の変化も無い。他の入力文脈は拒む。
    #[test]
    fn only_the_default_context_has_a_status(context in prop_oneof![Just(0u32), Just(FIRST_CONTEXT.saturating_add(1)), any::<u32>()], open in value()) {
        prop_assume!(context != FIRST_CONTEXT);
        let mut world = opened();
        let got = drive::<ImmSetOpenStatus>(&mut world, (Himc(context), Bool32(open)), CodePage::Japanese);
        let read = imm_get_open_status(world.imm(CodePage::Japanese), (Himc(context),));
        if context == 0 {
            prop_assert_eq!(got, Ok((vec![], Answer::fail(WinError::INVALID_HANDLE, 0))));
            prop_assert_eq!(read, Ok(Answer::new(0)));
        } else {
            prop_assert_eq!(got, Err(Halt::Refused(Imm32Case::UnknownContext.into())));
            prop_assert_eq!(read, Err(Halt::Refused(Imm32Case::UnknownContext.into())));
        }
        prop_assert!(world.contexts.statuses.is_empty());
    }

    /// 知らせの途中で送り先が壊れれば、残りを送らずに終える。外したウィンドウにフォーカスがあれば知らせない。
    #[test]
    fn notices_stop_when_the_target_is_gone(detached in any::<bool>()) {
        let mut world = opened();
        if detached {
            world.screen.associations.insert(Hwnd(2), 0);
        }
        let step = ImmSetConversionStatus::start(world.imm(CodePage::Japanese), (Himc(FIRST_CONTEXT), Flags(1), Flags(0))).map_err(stopped)?;
        match step {
            Step::Ask(_, next) => {
                prop_assert!(!detached);
                world.screen.windows.remove(&Hwnd(2));
                let after = ImmSetConversionStatus::resume(world.imm(CodePage::Japanese), next, Lresult(0)).map_err(stopped)?;
                prop_assert_eq!(after, Step::Done(Answer::fail(WinError::SUCCESS, 1)));
            }
            Step::Done(answer) => {
                prop_assert!(detached);
                prop_assert_eq!(answer, Answer::fail(WinError::SUCCESS, 1));
            }
        }
    }

    /// 変換中の文字のフォントは 932 だけで、同じ値でも一つ知らせる。
    #[test]
    fn composition_font_notifies_every_time(times in 1usize..4) {
        let mut world = opened();
        for _ in 0..times {
            let got = drive::<ImmSetCompositionFontA>(&mut world, (Himc(FIRST_CONTEXT), Va::new(0x100)), CodePage::Japanese);
            prop_assert_eq!(got, Ok((vec![10], Answer::fail(WinError::SUCCESS, 1))));
        }
        let got = drive::<ImmSetCompositionFontA>(&mut world, (Himc(FIRST_CONTEXT), Va::new(0x100)), CodePage::Western);
        prop_assert_eq!(got, Err(Halt::Refused(Imm32Case::WesternCompositionFont.into())));
    }

    /// NULL と自分のウィンドウは既定の IME のウィンドウ、他のスレッドのは拒み、無いウィンドウは ERROR_INVALID_WINDOW_HANDLE。
    #[test]
    fn default_window_depends_on_the_owner(hwnd in prop_oneof![Just(0u32), Just(2), Just(4), Just(6), any::<u32>()]) {
        let mut world = World::new();
        let got = imm_get_default_ime_wnd(world.imm(CodePage::Western), (Hwnd(hwnd),));
        let expected = match hwnd {
            0 | 2 | 4 => Ok(Answer::new(0x99)),
            6 => Err(Halt::Refused(Imm32Case::OtherThreadsWindow.into())),
            _ => Ok(Answer::fail(WinError::INVALID_WINDOW_HANDLE, 0)),
        };
        prop_assert_eq!(got, expected);
    }

    /// 方式を書く番地が NULL なら拒み、何も書かない。
    #[test]
    fn a_null_status_address_is_refused(first in any::<bool>()) {
        let mut world = opened();
        let (conversion, sentence) = if first { (0, 0x200) } else { (0x100, 0) };
        let got = imm_get_conversion_status(world.imm(CodePage::Japanese), (Himc(FIRST_CONTEXT), Va::new(conversion), Va::new(sentence)));
        prop_assert_eq!(got, Err(Halt::Refused(Imm32Case::NullStatusOut.into())));
        prop_assert!(world.memory.0.is_empty());
    }
}
