//! ウィンドウのフック: SetWindowsHookExA・W・CallNextHookEx・UnhookWindowsHookEx と、WH_GETMESSAGE の呼び出し。
//!
//! Windows 実機 (guest/hookown.golden): 後に掛けたフックから呼び、次を呼ぶかは関数が CallNextHookEx で決める。WH_GETMESSAGE は、
//! 取り出したメッセージ (残して見るものも) をゲストの MSG に書いた後で呼び、wParam は取り除くなら 1。関数の書き換えた MSG が
//! GetMessage と PeekMessage の答えになる。

use sake::win::portable::{CodeAt, MessageLparam, MessageWparam, MsgAt};
use kome::ThreadId;
use sake::end::End;
use sake::win::Reply;
use sake::win::api::{Api, TRUE, api, unsupported};
use sake::win::args::{Hinstance, HookHandle, Number, ThreadNumber};
use sake::win::callback::{Arg, Callback};
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake_num::{Absent, OrAbsent};
use sake_ordered::BTreeMap;
use sake_save::Save;

use crate::cases::User32Case;
use crate::then::UserThen;
use crate::{Message, User};

/// フックの関数の表。
pub static APIS: [Api; 4] = [
    api!(User32, "SetWindowsHookExA", portable set_windows_hook_ex),
    api!(User32, "SetWindowsHookExW", portable set_windows_hook_ex),
    api!(User32, "UnhookWindowsHookEx", portable unhook_windows_hook_ex),
    api!(User32, "CallNextHookEx", portable call_next_hook_ex),
];

/// 取り出すメッセージのフックの種類。
const WH_GETMESSAGE: i32 = 3;
/// 種類の番号の範囲 (WH_MSGFILTER から WH_MOUSE_LL まで)。
const KINDS: core::ops::RangeInclusive<i32> = -1..=14;
/// 最初に渡すハンドル。
const FIRST: u32 = 0x0001_0001;

/// 掛けた一つの WH_GETMESSAGE のフック。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
struct Hook {
    /// 掛けたスレッド。
    thread: ThreadId,
    /// 関数の番地。
    function: u32,
}

/// プロセスのフックの表。
#[derive(Debug, Default, Save)]
pub(crate) struct Hooks {
    /// 掛けているフック。ハンドルは増える順に渡すので、大きいほど後に掛けた。
    installed: BTreeMap<u32, Hook>,
    /// これまでに渡したハンドルの数。
    handed: u32,
    /// スレッドごとの、呼んでいる途中のフックのハンドル (入れ子の順)。
    running: BTreeMap<ThreadId, Vec<u32>>,
}

impl Hooks {
    /// スレッド `thread` の、ハンドル `below` より前に掛けたフックのうち、最後に掛けたもの。
    fn latest(&self, thread: ThreadId, below: Option<u32>) -> Option<(u32, Hook)> {
        let mut found = None;
        for (handle, hook) in &self.installed {
            if hook.thread == thread && below.is_none_or(|below| *handle < below) {
                found = Some((*handle, *hook));
            }
        }
        found
    }

    /// スレッド `thread` に、取り出しのフックがあるか。
    pub(crate) fn fetches(&self, thread: ThreadId) -> bool {
        self.latest(thread, None).is_some()
    }

    /// 終わったスレッド `thread` のフックを忘れる。
    pub(crate) fn exited(&mut self, thread: ThreadId) {
        self.installed.retain(|_, hook| hook.thread != thread);
        self.running.remove(&thread);
    }
}

/// 取り出して MSG に書いたメッセージの、返し方。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Taken {
    /// ゲストの MSG の番地。
    pub msg: MsgAt,
    /// GetMessage か。
    pub get: bool,
    /// 取り除いたか。
    pub removed: bool,
}

/// フックの関数が戻った後の続き。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum HookAfter {
    /// CallNextHookEx の呼んだ次の関数の値を返す。
    Next,
    /// 取り出しを終える。
    Fetched(Taken),
}

/// スレッド `thread` のフック (ハンドル `handle`) を引数 `args` で呼ぶ。
fn call(ctx: &mut Ctx<'_, '_, User>, thread: ThreadId, (handle, hook): (u32, Hook), args: [Arg; 3], after: HookAfter) -> Reply {
    ctx.dll_mut().local.hooks.running.entry(thread).or_default().push(handle);
    Reply::Call(Callback { target: hook.function, args: args.to_vec(), then: UserThen::Hook(after).then() })
}

/// 取り出して書いたメッセージ `message` を、フックがあれば見せてから返す。
///
/// # 契約
/// - 拒む: 最後のエラーを書けなければ `End`
/// - 後: 最後に掛けたフックを、code 0、wParam は取り除くなら 1、lParam は MSG で呼ぶ。無ければ返す @test(sake::guests hookown::the_default_host_matches_windows)
pub(crate) fn fetched(ctx: &mut Ctx<'_, '_, User>, thread: ThreadId, taken: Taken, message: Message) -> Result<Reply, End> {
    match ctx.dll().local.hooks.latest(thread, None) {
        Some(hook) => Ok(call(ctx, thread, hook, [Arg::Value(0), Arg::Value(u32::from(taken.removed)), Arg::Value(taken.msg.at().get())], HookAfter::Fetched(taken))),
        None => crate::retrieve::taken(ctx, message.message, taken.get, taken.removed),
    }
}

/// フックの関数が `result` を返した。
///
/// # 契約
/// - 拒む: MSG を読めなければ access violation の答え、kome の失敗なら `End`
/// - 後: CallNextHookEx の呼んだ関数ならその値、取り出しなら書き換えた後の MSG で返す @test(sake::guests hookown::the_default_host_matches_windows)
pub(crate) fn returned(ctx: &mut Ctx<'_, '_, User>, thread: ThreadId, after: HookAfter, result: u32) -> Result<Reply, End> {
    if let Some(running) = ctx.dll_mut().local.hooks.running.get_mut(&thread) {
        running.pop();
    }
    match after {
        HookAfter::Next => Ok(Reply::Return(result)),
        HookAfter::Fetched(taken) => match crate::msg::read_msg(ctx, taken.msg)? {
            Ok(message) => crate::retrieve::taken(ctx, message.message, taken.get, taken.removed),
            Err(reply) => Ok(reply),
        },
    }
}

/// `SetWindowsHookExA(idHook, lpfn, hmod, dwThreadId)` と `SetWindowsHookExW`。WH_GETMESSAGE のフックは文字のメッセージを
/// 掛けた関数の文字種で見るが (guest/hookw.golden)、列に入る文字は ASCII だけなので、二つは同じ値になる。
///
/// # 契約
/// - 拒む: 関数も種類も正しくない、WH_GETMESSAGE の他の種類、全てのスレッド、呼んだスレッドの他に掛けるなら `Unsupported`
/// - 後: 関数が NULL なら ERROR_INVALID_FILTER_PROC、範囲の外の種類は ERROR_INVALID_HOOK_FILTER、モジュール無しで全てのスレッドは ERROR_HOOK_NEEDS_HMOD、無いスレッドは ERROR_INVALID_PARAMETER で NULL。他はハンドル @test(sake::guests hookown::the_default_host_matches_windows) @test(sake::guests hookw::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, (Number, CodeAt, Hinstance, ThreadNumber)) -> Result<Reply, End>)]
fn set_windows_hook_ex(ctx: &mut Ctx<'_, '_, User>, (kind, function, module, id): (Number, CodeAt, Hinstance, ThreadNumber)) -> Result<Reply, End> {
    const API: &str = "SetWindowsHookEx";
    let kind = kind.0.cast_signed();
    if !KINDS.contains(&kind) {
        if function.at().get() == 0 {
            return Err(unsupported(API, User32Case::HookTwoRefusals));
        }
        return ctx.fail(WinError::INVALID_HOOK_FILTER, 0);
    }
    if function.at().get() == 0 {
        return ctx.fail(WinError::INVALID_FILTER_PROC, 0);
    }
    if id.0 == 0 {
        if module.0 == 0 {
            return ctx.fail(WinError::HOOK_NEEDS_HMOD, 0);
        }
        return Err(unsupported(API, User32Case::HookGlobal));
    }
    let thread = ctx.thread();
    match ctx.core().thread_with_id(id.0) {
        Some(found) if found == thread => {}
        Some(_) => return Err(unsupported(API, User32Case::HookOtherThread)),
        None => {
            // 他のプロセスのスレッドがある間は、無い番号か他のプロセスの番号かが分からない。
            if ctx.dll().queues.any_thread(|queued| ctx.core().teb_of(queued).is_none()) {
                return Err(unsupported(API, User32Case::HookOtherThread));
            }
            return ctx.fail(WinError::INVALID_PARAMETER, 0);
        }
    }
    if kind != WH_GETMESSAGE {
        return Err(unsupported(API, User32Case::HookKind));
    }
    let hooks = &mut ctx.dll_mut().local.hooks;
    let handle = hooks.handed.checked_add(FIRST).ok_or(unsupported(API, User32Case::HookHandlesExhausted))?;
    hooks.handed = hooks.handed.checked_add(1).ok_or(unsupported(API, User32Case::HookHandlesExhausted))?;
    hooks.installed.insert(handle, Hook { thread, function: function.at().get() });
    Ok(Reply::Return(handle))
}

/// `UnhookWindowsHookEx(hhk)`。
///
/// # 契約
/// - 後: 掛けているフックなら外して TRUE、他は ERROR_INVALID_HOOK_HANDLE で FALSE @test(sake::guests hookown::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, (HookHandle,)) -> Result<Reply, End>)]
fn unhook_windows_hook_ex(ctx: &mut Ctx<'_, '_, User>, (handle,): (HookHandle,)) -> Result<Reply, End> {
    match ctx.dll_mut().local.hooks.installed.remove(&handle.0) {
        Some(_) => Ok(Reply::Return(TRUE)),
        None => ctx.fail(WinError::INVALID_HOOK_HANDLE, 0),
    }
}

/// 次のフックが受ける nCode: 渡した値の下の 16 ビット (Windows 実機 guest/hookchain.golden)。
///
/// # 契約
/// - 後: 下の 16 ビット @test(sake::guests hookchain::the_default_host_matches_windows)
fn next_code(Number(code): Number) -> u32 {
    let [low, high, ..] = code.to_le_bytes();
    u32::from(u16::from_le_bytes([low, high]))
}

/// `CallNextHookEx(hhk, nCode, wParam, lParam)`。`hhk` は見ない。
///
/// # 契約
/// - 後: 呼んでいる途中のフックより前に掛けたフックがあれば呼んでその値、無いかフックの外なら 0 @test(sake::guests hookown::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, (HookHandle, Number, MessageWparam, MessageLparam)) -> Result<Reply, End>)]
fn call_next_hook_ex(ctx: &mut Ctx<'_, '_, User>, (_, code, wparam, lparam): (HookHandle, Number, MessageWparam, MessageLparam)) -> Result<Reply, End> {
    let thread = ctx.thread();
    let hooks = &ctx.dll().local.hooks;
    let current = hooks.running.get(&thread).and_then(|running| running.last()).copied();
    let next = current.and_then(|current| hooks.latest(thread, Some(current)));
    let answer = next.map(|hook| call(ctx, thread, hook, [Arg::Value(next_code(code)), Arg::Exact(wparam.0), Arg::Exact(lparam.0)], HookAfter::Next));
    Ok(answer.absent(Absent::Empty, Reply::Return(0)))
}
