//! ウィンドウのフックの表と、SetWindowsHookExA・W・UnhookWindowsHookEx・CallNextHookEx。
//!
//! Windows 実機 (guest/hookown.golden): 後に掛けたフックから呼び、次を呼ぶかは関数が CallNextHookEx で決める。

#[cfg(test)]
mod tests;

use kome::ThreadId;
use sake_core::end::Case;
use sake_kernel32_core::handles::ThreadIds;
use sake_ordered::BTreeMap;
use sake_save::Save;
use sake_winapi::args::{Hinstance, HookHandle, Number, ThreadNumber};
use sake_winapi::error::WinError;
use sake_winapi::portable::{CodeAt, MessageLparam, MessageWparam};
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};
use sake_winapi::word::TRUE;

use crate::cases::User32Case;

/// 掛けられるフックの種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Kind {
    /// WH_GETMESSAGE: 取り出したメッセージを見る。
    Fetched,
    /// WH_CALLWNDPROC: 手続きへ送るメッセージを見る。sake が送るものだけで、IME などの実機が自分で作るウィンドウ宛ては無い。
    Sent,
}

impl Kind {
    /// idHook が `number` の種類。
    const fn numbered(number: i32) -> Option<Kind> {
        match number {
            3 => Some(Kind::Fetched),
            4 => Some(Kind::Sent),
            _ => None,
        }
    }
}
/// 種類の番号の範囲 (WH_MSGFILTER から WH_MOUSE_LL まで)。
const KINDS: core::ops::RangeInclusive<i32> = -1..=14;
/// 最初に渡すハンドル。
const FIRST: u32 = 0x0001_0001;

/// 掛けた一つのフック。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Hook {
    /// 掛けたスレッド。
    pub thread: ThreadId,
    /// 種類。
    pub kind: Kind,
    /// 関数の番地。
    pub function: u32,
}

/// プロセスのフックの表。
#[derive(Debug, Default, Save)]
pub struct Hooks {
    /// 掛けているフック。ハンドルは増える順に渡すので、大きいほど後に掛けた。
    installed: BTreeMap<u32, Hook>,
    /// これまでに渡したハンドルの数。
    handed: u32,
    /// スレッドごとの、呼んでいる途中のフックのハンドルと種類 (入れ子の順)。外した後も次のフックが分かる。
    running: BTreeMap<ThreadId, Vec<(u32, Kind)>>,
}

impl Hooks {
    /// スレッド `thread` の種類 `kind` の、ハンドル `below` より前に掛けたフックのうち、最後に掛けたもの。
    ///
    /// # 契約
    /// - 後: 上の通り。無ければ `None` @test(the_latest_hook_of_a_thread_comes_first)
    #[must_use]
    pub fn latest(&self, (thread, kind): (ThreadId, Kind), below: Option<u32>) -> Option<(u32, Hook)> {
        let mut found = None;
        for (handle, hook) in &self.installed {
            if hook.thread == thread && hook.kind == kind && below.is_none_or(|below| *handle < below) {
                found = Some((*handle, *hook));
            }
        }
        found
    }

    /// スレッド `thread` に、取り出しのフックがあるか。
    #[must_use]
    pub fn fetches(&self, thread: ThreadId) -> bool {
        self.latest((thread, Kind::Fetched), None).is_some()
    }

    /// フック `hook` を掛けて、ハンドルを返す。ハンドルが尽きれば `None`。
    ///
    /// # 契約
    /// - 後: 前に渡したどれよりも大きいハンドル @test(the_latest_hook_of_a_thread_comes_first)
    pub fn install(&mut self, hook: Hook) -> Option<u32> {
        let handle = self.handed.checked_add(FIRST)?;
        self.handed = self.handed.checked_add(1)?;
        self.installed.insert(handle, hook);
        Some(handle)
    }

    /// フック `handle` を呼び始めた。
    pub fn enter(&mut self, thread: ThreadId, (handle, hook): (u32, Hook)) {
        self.running.entry(thread).or_default().push((handle, hook.kind));
    }

    /// 最後に呼び始めたフックが戻った。
    pub fn leave(&mut self, thread: ThreadId) {
        if let Some(running) = self.running.get_mut(&thread) {
            running.pop();
        }
    }

    /// 呼んでいる途中のフックより前に掛けたフック。フックの外なら `None`。
    ///
    /// # 契約
    /// - 後: 上の通り @test(the_next_hook_is_the_one_installed_before)
    #[must_use]
    pub fn next(&self, thread: ThreadId) -> Option<(u32, Hook)> {
        let (current, kind) = self.running.get(&thread)?.last().copied()?;
        self.latest((thread, kind), Some(current))
    }

    /// 終わったスレッド `thread` のフックを忘れる。
    pub fn exited(&mut self, thread: ThreadId) {
        self.installed.retain(|_, hook| hook.thread != thread);
        self.running.remove(&thread);
    }
}

/// フックの関数の状態。
pub struct Hooking<'a> {
    /// フックの表。
    pub hooks: &'a mut Hooks,
    /// スレッドの番号の表。
    pub ids: &'a dyn ThreadIds,
    /// このプロセスにないスレッドの、メッセージの列があるか。
    pub foreign: bool,
    /// 呼んだスレッド。
    pub thread: ThreadId,
}

fn refused(case: User32Case) -> Halt {
    Halt::Refused(Case::from(case))
}

/// `SetWindowsHookExA(idHook, lpfn, hmod, dwThreadId)` と `SetWindowsHookExW`。WH_GETMESSAGE のフックは文字のメッセージを
/// 掛けた関数の文字種で見るが (guest/hookw.golden)、列に入る文字は ASCII だけなので、二つは同じ値になる。
///
/// # Errors
///
/// 関数も種類も正しくない、WH_GETMESSAGE と WH_CALLWNDPROC の他の種類、全てのスレッド、呼んだスレッドの他に掛ける、ハンドルが尽きた。
///
/// # 契約
/// - 後: 関数が NULL なら ERROR_INVALID_FILTER_PROC、範囲の外の種類は ERROR_INVALID_HOOK_FILTER、モジュール無しで全てのスレッドは ERROR_HOOK_NEEDS_HMOD、無いスレッドは ERROR_INVALID_PARAMETER で NULL。他はハンドル @test(only_a_message_hook_on_the_calling_thread_installs) @test(sake::guests hookown::the_default_host_matches_windows) @test(sake::guests hookw::the_default_host_matches_windows)
pub fn set_windows_hook_ex(view: Hooking<'_>, (kind, function, module, id): (Number, CodeAt, Hinstance, ThreadNumber)) -> Result<Answer, Halt> {
    let kind = kind.0.cast_signed();
    let function = function.at().get();
    if !KINDS.contains(&kind) {
        return if function == 0 { Err(refused(User32Case::HookTwoRefusals)) } else { Ok(Answer::fail(WinError::INVALID_HOOK_FILTER, 0)) };
    }
    if function == 0 {
        return Ok(Answer::fail(WinError::INVALID_FILTER_PROC, 0));
    }
    if id.0 == 0 {
        return if module.0 == 0 { Ok(Answer::fail(WinError::HOOK_NEEDS_HMOD, 0)) } else { Err(refused(User32Case::HookGlobal)) };
    }
    match view.ids.thread_with_id(id.0) {
        Some(found) if found == view.thread => {}
        Some(_) => return Err(refused(User32Case::HookOtherThread)),
        // 他のプロセスのスレッドがある間は、無い番号か他のプロセスの番号かが分からない。
        None if view.foreign => return Err(refused(User32Case::HookOtherThread)),
        None => return Ok(Answer::fail(WinError::INVALID_PARAMETER, 0)),
    }
    let Some(kind) = Kind::numbered(kind) else { return Err(refused(User32Case::HookKind)) };
    let handle = view.hooks.install(Hook { thread: view.thread, kind, function }).ok_or(refused(User32Case::HookHandlesExhausted))?;
    Ok(Answer::new(handle))
}

/// `UnhookWindowsHookEx(hhk)`。
///
/// # Errors
///
/// 失敗しない。
///
/// # 契約
/// - 後: 掛けているフックなら外して TRUE、他は ERROR_INVALID_HOOK_HANDLE で FALSE @test(only_a_message_hook_on_the_calling_thread_installs) @test(sake::guests hookown::the_default_host_matches_windows)
pub fn unhook_windows_hook_ex(view: Hooking<'_>, (handle,): (HookHandle,)) -> Result<Answer, Halt> {
    Ok(match view.hooks.installed.remove(&handle.0) {
        Some(_) => Answer::new(TRUE),
        None => Answer::fail(WinError::INVALID_HOOK_HANDLE, 0),
    })
}

/// 次のフックの呼び出し。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CallHook {
    /// 関数の番地。
    pub function: u32,
    /// nCode。
    pub code: u32,
    /// wParam。
    pub wparam: u64,
    /// lParam。
    pub lparam: u64,
}

impl Ask for CallHook {
    type Reply = u32;
}

/// 次のフックが受ける nCode: 渡した値の下の 16 ビット (Windows 実機 guest/hookchain.golden)。
///
/// # 契約
/// - 後: 下の 16 ビット @test(the_next_code_keeps_the_low_word) @test(sake::guests hookchain::the_default_host_matches_windows)
#[must_use]
pub fn next_code(Number(code): Number) -> u32 {
    let [low, high, ..] = code.to_le_bytes();
    u32::from(u16::from_le_bytes([low, high]))
}

/// `CallNextHookEx(hhk, nCode, wParam, lParam)`。`hhk` は見ない。
///
/// # 契約
/// - 後: 呼んでいる途中のフックより前に掛けたフックがあれば呼んでその値、無いかフックの外なら 0 @test(the_next_hook_is_the_one_installed_before) @test(sake::guests hookown::the_default_host_matches_windows)
pub struct CallNextHook;

impl Operation for CallNextHook {
    type Args = (HookHandle, Number, MessageWparam, MessageLparam);
    type State<'a> = Hooking<'a>;
    type Ask = CallHook;
    type Next = ();

    fn start(view: Hooking<'_>, (_, code, wparam, lparam): Self::Args) -> Result<Step<CallHook, ()>, Halt> {
        let Some((handle, hook)) = view.hooks.next(view.thread) else { return Ok(Step::Done(Answer::new(0))) };
        view.hooks.enter(view.thread, (handle, hook));
        Ok(Step::Ask(CallHook { function: hook.function, code: next_code(code), wparam: wparam.0, lparam: lparam.0 }, ()))
    }

    fn resume(view: Hooking<'_>, (): (), result: u32) -> Result<Step<CallHook, ()>, Halt> {
        view.hooks.leave(view.thread);
        Ok(Step::Done(Answer::new(result)))
    }
}
