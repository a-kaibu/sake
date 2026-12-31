//! 列挙の性質。

use kome::ThreadId;
use proptest::prelude::*;
use sake_winapi::args::{Hwnd, Param, ThreadNumber};
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::{Halt, Operation, Step};
use sake_winapi::word::{FALSE, TRUE};

use super::{Catalog, EnumAsk, EnumChildWindows, EnumReply, EnumThreadWindows, EnumWindows, Next, View};
use crate::stray::Handles;
use crate::testing::{thread_of, windows_of};
use crate::windows::Windows;

struct Table {
    windows: Windows,
    lists: bool,
    ime: Vec<Hwnd>,
}

impl Handles for Table {
    fn combo_list(&self, _: Hwnd) -> bool {
        false
    }
    fn ime_window(&self, hwnd: Hwnd) -> bool {
        self.ime.contains(&hwnd)
    }
}

impl Catalog for Table {
    fn windows(&self) -> &Windows {
        &self.windows
    }
    fn has_list(&self) -> bool {
        self.lists
    }
    fn is_list_window(&self, _: Hwnd) -> bool {
        false
    }
    fn listing(&self) -> Vec<Hwnd> {
        self.windows.keys().rev().copied().collect()
    }
    fn ime_listed(&mut self, _: ThreadId, _: bool) -> Result<Vec<Hwnd>, Halt> {
        Ok(self.ime.clone())
    }
    fn queued(&self, _: ThreadId) -> bool {
        false
    }
}

fn view(table: &mut Table) -> View<'_> {
    View { catalog: table, thread: thread_of(1), japanese: false }
}

fn table(count: u32) -> Table {
    let opened: Vec<(Hwnd, u32)> = (1..=count).map(|index| (Hwnd(index.wrapping_mul(2)), 1)).collect();
    Table { windows: windows_of(&opened), lists: false, ime: Vec::new() }
}

/// 呼び返しが `answers` の順に答えるときに呼ぶウィンドウと、列挙の答え。
fn drive(table: &mut Table, mut step: Step<EnumAsk, Next>, answers: &[u32]) -> Option<(Vec<Hwnd>, u32)> {
    let mut called = Vec::new();
    let mut answers = answers.iter().copied();
    loop {
        match step {
            Step::Done(answer) => return Some((called, answer.value)),
            Step::Ask(EnumAsk::Call { hwnd, .. }, next) => {
                called.push(hwnd);
                let reply = EnumReply::Returned(answers.next().unwrap_or(1));
                step = EnumWindows::resume(view(table), next, reply).ok()?;
            }
            Step::Ask(EnumAsk::Thread(_), next) => {
                step = EnumThreadWindows::resume(view(table), next, EnumReply::Thread(Some(thread_of(1)))).ok()?;
            }
        }
    }
}

proptest! {
    /// 隠れた最上位のウィンドウは新しい順に全て呼び、呼び返しが 0 を返した所で FALSE で止まる。
    #[test]
    fn newest_first_until_the_callback_refuses(count in 0_u32..6, stop in proptest::option::of(0_usize..6)) {
        let mut all = table(count);
        let started = EnumWindows::start(view(&mut all), (Va::new(1), Param(2))).ok();
        let mut answers = vec![7_u32; 6];
        if let Some(slot) = stop.and_then(|at| answers.get_mut(at)) {
            *slot = 0;
        }
        let ran = started.and_then(|step| drive(&mut all, step, &answers));
        let newest: Vec<Hwnd> = (1..=count).rev().map(|index| Hwnd(index.wrapping_mul(2))).collect();
        let stopped = stop.filter(|&at| at < newest.len());
        let expected = stopped.map_or_else(
            || (newest.clone(), if count == 0 { TRUE } else { 7 }),
            |at| (newest.iter().copied().take(at.saturating_add(1)).collect(), FALSE),
        );
        prop_assert_eq!(ran, Some(expected));
    }

    /// EnumThreadWindows は重なりの順で呼び、IME のウィンドウを終わりに渡す。番号 0 は扱わない。
    #[test]
    fn a_thread_gets_its_windows_then_the_ime_window(count in 1_u32..6, id in 1_u32..100) {
        let mut all = table(count);
        all.ime = vec![Hwnd(999)];
        let started = EnumThreadWindows::start(view(&mut all), (ThreadNumber(id), Va::new(1), Param(2))).ok();
        let ran = started.and_then(|step| drive(&mut all, step, &[]));
        let mut order: Vec<Hwnd> = (1..=count).rev().map(|index| Hwnd(index.wrapping_mul(2))).collect();
        order.push(Hwnd(999));
        prop_assert_eq!(ran, Some((order, 1)));
        let zero = EnumThreadWindows::start(view(&mut all), (ThreadNumber(0), Va::new(1), Param(2)));
        prop_assert!(matches!(zero, Err(Halt::Refused(_))));
    }

    /// 無いスレッドは呼ばずに TRUE で ERROR_INVALID_PARAMETER。
    #[test]
    fn an_unknown_thread_is_an_invalid_parameter(number in 2_u32..100) {
        let mut all = table(1);
        let next = Next::Thread { proc: 1, data: 2 };
        let step = EnumThreadWindows::resume(view(&mut all), next, EnumReply::Thread(Some(thread_of(number))));
        let Ok(Step::Done(answer)) = step else { return Err(TestCaseError::fail("呼び返しを呼んだ")) };
        prop_assert_eq!((answer.value, answer.error), (TRUE, Some(WinError::INVALID_PARAMETER)));
    }

    /// 子の列挙で無い親は ERROR_INVALID_WINDOW_HANDLE、子が無ければ呼ばずに FALSE。開く一覧があれば最上位の列挙は扱わない。
    #[test]
    fn children_of_a_missing_or_childless_window(absent in 100_u32..200) {
        let mut all = table(1);
        let Ok(Step::Done(missing)) = EnumChildWindows::start(view(&mut all), (Hwnd(absent), Va::new(1), Param(2))) else { return Err(TestCaseError::fail("呼んだ")) };
        prop_assert_eq!((missing.value, missing.error), (FALSE, Some(WinError::INVALID_WINDOW_HANDLE)));
        let Ok(Step::Done(childless)) = EnumChildWindows::start(view(&mut all), (Hwnd(2), Va::new(1), Param(2))) else { return Err(TestCaseError::fail("呼んだ")) };
        prop_assert_eq!((childless.value, childless.error), (FALSE, None));
        all.lists = true;
        let listed = EnumWindows::start(view(&mut all), (Va::new(1), Param(2)));
        prop_assert!(matches!(listed, Err(Halt::Refused(_))));
    }
}
