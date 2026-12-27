//! メッセージとタイマの関数: 送る (手続きを直に呼ぶ)、投函する、取り出す (待つ)、配る、タイマ。

use sake_user32_core::notify::{Notify, Refusal, notify, timeout_flags_known};
use sake_save::Save;
use sake::win::args::{Flags, Lparam, MessageNumber, Millis, Number, ThreadNumber, TimerNumber, Wparam};
use crate::cases::User32Case;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use crate::User;
use crate::Setting;
use crate::seq::Words;
use sake_user32_core::changes::MessageRange;
use sake::win::abi::{self, Guest};
use kome::{SignalMode, SignalOp, SignalSpec, ThreadId};

use super::dialog::DialogStep;
use super::paint::PaintSender;
use super::api::{procedure_args, send, window_or_fail};
use super::postable::{LAST_MESSAGE, PostTo, Posting, posting};
use super::retrieve::{How, Out, Retrieve, retrieve_with};
use super::{Encoding, Filter, Hwnd, Message, Queue, Target, TickCount, WM_TIMER};
use sake::end::{End, or_limit};

use sake::guest::Va;
use sake::win::api::{FALSE, TRUE, unsupported};
use crate::then::UserThen;
use sake::win::callback::{Arg, Callback, Then};
use sake::win::{Env, Reply, access_violation, state};

/// HWND_BROADCAST。
const HWND_BROADCAST: u32 = 0xFFFF;
/// GetMessageA・PeekMessageA の hwnd の -1 (スレッドへのメッセージだけ)。
pub(super) const THREAD_ONLY: u32 = 0xFFFF_FFFF;
/// PM_REMOVE・PM_NOYIELD。
const PM_REMOVE: u32 = 0x0001;
const PM_NOYIELD: u32 = 0x0002;

/// `thread` の列を、無ければ作る。
///
/// # 契約
/// - 拒む: 起こす合図を作れなければ `End` で何も変えない
/// - 後: `thread` のメッセージの列がある (無ければ起こす合図を `thread` のプロセスに作る。別のプロセスのスレッドの列も同じ) @test(sake::guests childproc::the_default_host_matches_windows)
/// - 変える: env, user
/// - 失敗: 変えうる env — 借りるだけで、kome の `create_object` は失敗では何も作らない (kome の契約)
pub(crate) fn ensure_queue(user: &mut User, env: &mut Env<'_>, thread: ThreadId) -> Result<(), End> {
    if !user.queues.contains(&thread) {
        let process = env.kernel.process_of(thread).map_err(End::from)?;
        let spec = SignalSpec::new(SignalMode::Consume, 1);
        let wake = or_limit(env.kernel.create_object(process, spec))?.map_err(End::Limit)?;
        user.queues.insert(thread, Queue::new(wake, env.kernel.now()));
    }
    Ok(())
}

/// 文脈の DLL の `thread` の列を、無ければ作る ([`ensure_queue`])。
///
/// # 契約
/// - 拒む: [`ensure_queue`] の拒むもの
/// - 後: `thread` のメッセージの列がある @test(the_gui_scenario_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`ensure_queue`] に従う
pub(crate) fn ensure_queue_in(ctx: &mut Ctx<'_, '_, User>, thread: ThreadId) -> Result<(), End> {
    let (user, _, env) = ctx.parts();
    ensure_queue(user, env, thread)
}

/// `thread` の列を貸す。
pub(crate) fn queue(user: &mut User, thread: ThreadId) -> Result<&mut Queue, End> {
    user.queues.get_mut(&thread).ok_or(state("メッセージの列が無い"))
}

/// `thread` の列へ積み、待っている GetMessageA へ知らせる。
pub fn post(user: &mut User, env: &mut Env<'_>, thread: ThreadId, message: Message) -> Result<(), End> {
    ensure_queue(user, env, thread)?;
    let entry = queue(user, thread)?;
    entry.post(message);
    let wake = entry.wake;
    signal_from(env, thread, wake)
}

/// ウィンドウ `hwnd` の持ち主のスレッドの列へ、今の時刻とカーソルの位置でメッセージを積む。無いウィンドウなら何もしない。
///
/// # 契約
/// - 拒む: 列に積めなければ `End`
/// - 後: ウィンドウがあれば持ち主の列に積んだ @test(sake::guests dxginotify::the_default_host_matches_windows)
/// - 変える: user, env
/// - 失敗: 変えうる user, env — 列を作る途中で止まる
pub fn post_to_window(user: &mut User, env: &mut Env<'_>, hwnd: Hwnd, Words { message, wparam, lparam }: Words) -> Result<(), End> {
    let Some(owner) = user.window(hwnd.0).map(|window| window.thread) else { return Ok(()) };
    let time = TickCount::at(env.kernel.now());
    let pt = user.desktop.cursor;
    post(user, env, owner, Message { hwnd: hwnd.0, message, wparam, lparam, time, pt })
}

/// スレッド `thread` (どのプロセスのものでも) のプロセスから、資源 `object` の印を立てる (列や答えの待ちを起こす)。
///
/// # 契約
/// - 拒む: kome が知らないスレッドか、kome の失敗なら `End`
/// - 後: `thread` のプロセスから `object` の印を一つ立てる @test(sake::guests childproc::the_default_host_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — kome の失敗
pub(crate) fn signal_from(env: &mut Env<'_>, thread: ThreadId, object: kome::ObjectId) -> Result<(), End> {
    let owner = env.kernel.process_of(thread).map_err(End::from)?;
    env.kernel.signal(owner, object, SignalOp::Set(1))?;
    Ok(())
}

/// GetMessageA・PeekMessageA の hwnd を選び方にする。無効なウィンドウなら `None`。
fn target(ctx: &Ctx<'_, '_, User>, hwnd: u32) -> Option<Target> {
    match hwnd {
        0 => Some(Target::Any),
        THREAD_ONLY => Some(Target::Thread),
        hwnd => ctx.dll().window(hwnd).map(|_| Target::Window(Hwnd(hwnd))),
    }
}

/// 既定の IME のウィンドウは [`super::ime::control`]。無効なウィンドウは INVALID_WINDOW_HANDLE で 0。別のスレッドのウィンドウはそのスレッドが手続きを呼んだ答えまで待つ。
#[flux_rs::spec(fn(&mut Ctx<User>, (Hwnd, MessageNumber, Wparam, Lparam)) -> Result<Reply, End>)]
pub(super) fn send_message_a(ctx: &mut Ctx<'_, '_, User>, args: (Hwnd, MessageNumber, Wparam, Lparam)) -> Result<Reply, End> {
    send_message(ctx, Encoding::Ansi, args)
}

/// SendMessageA と SendMessageW の共通。
///
/// # 契約
/// - 拒む: HWND_BROADCAST、別のスレッドのウィンドウ、文字種の違うウィンドウへの文字を運ぶメッセージ、既定の IME のウィンドウへの測っていないメッセージなら `End`
/// - 後: 無効なウィンドウは INVALID_WINDOW_HANDLE で 0。既定の IME のウィンドウは [`super::imewnd::sent`]。そうでなければ手続きを呼び、その値を返す @test(sake::guests msgwide::the_default_host_matches_windows) @test(sake::guests immwnd::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Encoding, (Hwnd, MessageNumber, Wparam, Lparam)) -> Result<Reply, End>)]
pub(super) fn send_message(ctx: &mut Ctx<'_, '_, User>, encoding: Encoding, (hwnd, message, wparam, lparam): (Hwnd, MessageNumber, Wparam, Lparam)) -> Result<Reply, End> {
    let api = encoding.pick("SendMessageA", "SendMessageW");
    if hwnd.0 == HWND_BROADCAST {
        return Err(unsupported(api, User32Case::Broadcast));
    }
    if super::imewnd::is_own(ctx, hwnd.0)? {
        return super::imewnd::sent(ctx, (message, wparam, lparam));
    }
    let thread = ctx.thread();
    let window = match window_or_fail(ctx, hwnd.0, 0)? {
        Ok(window) => window,
        Err(reply) => return Ok(reply),
    };
    let owner = window.thread;
    super::wintext::same_encoding(ctx, api, encoding, hwnd, message.0)?;
    if owner != thread {
        return super::sent::send_to_other_thread(ctx, api, owner, hwnd, message.0, wparam.0, lparam.0);
    }
    send(ctx, hwnd, message.0, Arg::Value(wparam.0), Arg::Value(lparam.0), Then::Result)
}

/// 手続きの答えを `out` (NULL でなければ) へ書いて TRUE を返す。
///
/// # 契約
/// - 拒む: 書けない番地は `Unsupported` (Windows で測っていない)
/// - 後: 上の通り。手続きの置いた最後のエラーは変えない (guest/sendtimeout.golden の a.normal) @test(sake::guests sendtimeout::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地と値はどの値でも (書くだけ)
pub(crate) fn timeout_returned(ctx: &mut Ctx<'_, '_, User>, out: Va, result: u32) -> Result<Reply, End> {
    write_result(ctx, "SendMessageTimeoutA", out, result)?;
    Ok(Reply::Return(TRUE))
}

/// `out` が NULL でなければ `value` を書く。
///
/// # 契約
/// - 拒む: 書けない番地は `Unsupported`
/// - 後: 上の通り @test(sake::guests sendtimeout::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地と値はどの値でも (書くだけ)
fn write_result(ctx: &mut Ctx<'_, '_, User>, api: &'static str, out: Va, value: u32) -> Result<(), End> {
    if out.get() == 0 {
        return Ok(());
    }
    if abi::write_bytes(ctx.core().process, ctx.env(), out, &value.to_le_bytes()).or_fault()?.is_err() {
        return Err(unsupported(api, User32Case::UnwritableSendResult));
    }
    Ok(())
}

/// `SendMessageTimeoutA(hwnd, message, wparam, lparam, fuFlags, uTimeout, lpdwResult)`。
///
/// # 契約
/// - 拒む: [`send_message_timeout`] の拒むもの
/// - 後: [`send_message_timeout`] の A 版 @test(sake::guests sendtimeout::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`send_message_timeout`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
pub(super) fn send_message_timeout_a(ctx: &mut Ctx<'_, '_, User>, args: TimeoutArgs) -> Result<Reply, End> {
    send_message_timeout(ctx, (Encoding::Ansi, "SendMessageTimeoutA"), args)
}

/// `SendMessageTimeoutW(hwnd, message, wparam, lparam, fuFlags, uTimeout, lpdwResult)`。
///
/// # 契約
/// - 拒む: [`send_message_timeout`] の拒むもの
/// - 後: [`send_message_timeout`] の W 版 @test(sake::guests sendtimeout::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`send_message_timeout`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
pub(super) fn send_message_timeout_w(ctx: &mut Ctx<'_, '_, User>, args: TimeoutArgs) -> Result<Reply, End> {
    send_message_timeout(ctx, (Encoding::Wide, "SendMessageTimeoutW"), args)
}

/// SendMessageTimeoutA・W の引数。
type TimeoutArgs = (Hwnd, MessageNumber, Wparam, Lparam, Flags, Millis, Va);

/// SendMessageTimeoutA と SendMessageTimeoutW の共通。同じスレッドのウィンドウは待たないので、旗と期限は結果を変えない。
///
/// # 契約
/// - 拒む: HWND_BROADCAST、知らない旗、別のスレッドのウィンドウ、既定の IME のウィンドウ、文字種の違うウィンドウへの文字を運ぶメッセージなら `Unsupported`
/// - 後: 無いウィンドウは `out` に 0 を書き ERROR_INVALID_WINDOW_HANDLE で 0 (guest/sendtimeout.golden の a.gone)。他は手続きを呼び [`timeout_returned`] @test(sake::guests sendtimeout::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
fn send_message_timeout(ctx: &mut Ctx<'_, '_, User>, (encoding, api): (Encoding, &'static str), (hwnd, message, wparam, lparam, flags, _millis, out): TimeoutArgs) -> Result<Reply, End> {
    if hwnd.0 == HWND_BROADCAST {
        return Err(unsupported(api, User32Case::Broadcast));
    }
    if !timeout_flags_known(flags.0) {
        return Err(unsupported(api, User32Case::OtherSendTimeoutFlags));
    }
    if super::imewnd::is_own(ctx, hwnd.0)? {
        return Err(unsupported(api, User32Case::SendTimeoutToImeWindow));
    }
    let thread = ctx.thread();
    let Some(owner) = ctx.dll().window(hwnd.0).map(|window| window.thread) else {
        write_result(ctx, api, out, 0)?;
        return ctx.fail(WinError::INVALID_WINDOW_HANDLE, 0);
    };
    super::wintext::same_encoding(ctx, api, encoding, hwnd, message.0)?;
    if owner != thread {
        return Err(unsupported(api, User32Case::OtherThreadsWindow));
    }
    send(ctx, hwnd, message.0, Arg::Value(wparam.0), Arg::Value(lparam.0), UserThen::Timeout { out }.then())
}

/// 知らせを断る最後のエラー。
const fn refused(refusal: Refusal) -> WinError {
    match refusal {
        Refusal::SyncOnly => WinError::MESSAGE_SYNC_ONLY,
        Refusal::InvalidParameter => WinError::INVALID_PARAMETER,
        Refusal::InvalidAddress => WinError::INVALID_ADDRESS,
        Refusal::AccessDenied => WinError::ACCESS_DENIED,
        Refusal::InvalidWindowHandle => WinError::INVALID_WINDOW_HANDLE,
    }
}

/// `SendNotifyMessageA(hwnd, message, wparam, lparam)`。
///
/// # 契約
/// - 拒む: [`send_notify_message`] の拒むもの
/// - 後: [`send_notify_message`] の A 版 @test(sake::guests notify::the_default_host_matches_windows) @test(sake::guests wideclass::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`send_notify_message`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hwnd, MessageNumber, Wparam, Lparam)) -> Result<Reply, End>)]
pub(super) fn send_notify_message_a(ctx: &mut Ctx<'_, '_, User>, args: (Hwnd, MessageNumber, Wparam, Lparam)) -> Result<Reply, End> {
    send_notify_message(ctx, (super::Encoding::Ansi, "SendNotifyMessageA"), args)
}

/// `SendNotifyMessageW(hwnd, message, wparam, lparam)`。
///
/// # 契約
/// - 拒む: [`send_notify_message`] の拒むもの
/// - 後: [`send_notify_message`] の W 版 @test(sake::guests wideclass::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`send_notify_message`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hwnd, MessageNumber, Wparam, Lparam)) -> Result<Reply, End>)]
pub(super) fn send_notify_message_w(ctx: &mut Ctx<'_, '_, User>, args: (Hwnd, MessageNumber, Wparam, Lparam)) -> Result<Reply, End> {
    send_notify_message(ctx, (super::Encoding::Wide, "SendNotifyMessageW"), args)
}

/// SendNotifyMessageA と SendNotifyMessageW の共通。
///
/// # 契約
/// - 拒む: HWND_BROADCAST、無いウィンドウ (測っていない)、ポインタを渡すメッセージの測っていない lParam、[`super::wintext::same_encoding`] と [`super::sent::notify_other_thread`] の拒むものは `Unsupported`
/// - 後: ポインタを渡すメッセージは [`notify`] の答えで FALSE。他は、同じスレッドのウィンドウは手続きをその場で呼んで TRUE、別のスレッドの
///   ウィンドウは [`super::sent::notify_other_thread`]。どちらも最後のエラーを変えない (guest/notify.golden) @test(sake::guests notify::the_default_host_matches_windows) @test(sake::guests wideclass::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 手続きを呼ぶか段を積む途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (Encoding, &str), (Hwnd, MessageNumber, Wparam, Lparam)) -> Result<Reply, End>)]
fn send_notify_message(ctx: &mut Ctx<'_, '_, User>, (encoding, api): (super::Encoding, &'static str), (hwnd, message, wparam, lparam): (Hwnd, MessageNumber, Wparam, Lparam)) -> Result<Reply, End> {
    if hwnd.0 == HWND_BROADCAST {
        return Err(unsupported(api, User32Case::Broadcast));
    }
    // 無いウィンドウへの知らせは測っていない。
    let owner = ctx.dll().window(hwnd.0).map(|window| window.thread).ok_or(unsupported(api, User32Case::MissingWindow))?;
    match notify(message.0, lparam.0 == 0) {
        Notify::Sends => {}
        Notify::Fails(refusal) => return ctx.fail(refused(refusal), FALSE),
        Notify::FailsSilently => return Ok(Reply::Return(FALSE)),
        Notify::Unmeasured => return Err(unsupported(api, User32Case::PostedPointer)),
    }
    super::wintext::same_encoding(ctx, api, encoding, hwnd, message.0)?;
    if owner != ctx.at().thread {
        return super::sent::notify_other_thread(ctx, api, owner, hwnd, message.0, wparam.0, lparam.0);
    }
    send(ctx, hwnd, message.0, Arg::Value(wparam.0), Arg::Value(lparam.0), Then::Value(TRUE))
}

/// CallWindowProcA が呼ぶ番地: 手続き `proc` (`wide` は W で登録したクラスの手続きか)。
///
/// # 契約
/// - 拒む: NULL は `NullWindowProc`、W のクラスの手続きは `WideClass` (どちらも Windows で測っていない) @kani(user_window_proc_target)
/// - 後: 他は `proc` そのもの @test(sake::guests ovlstatic::the_default_host_matches_windows) @kani(user_window_proc_target)
///
/// 篩型で絞らない: 番地はどの値でも (比べて写すだけ)
pub(super) const fn window_proc_target(proc: u32, wide: bool) -> Result<u32, User32Case> {
    if proc == 0 {
        return Err(User32Case::NullWindowProc);
    }
    if wide {
        return Err(User32Case::WideClass);
    }
    Ok(proc)
}

/// # 契約
/// - 拒む: NULL の手続き、W で登録したクラスの手続き (文字の変換を測っていない) なら `End`
/// - 後: 手続き `proc` を (hwnd, message, wparam, lparam) で呼び、その値を返す。ウィンドウを確かめず、最後のエラーを変えない (Windows 実機 guest/ovlstatic.golden の after) @test(sake::guests ovlstatic::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って渡すだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (Va, Hwnd, MessageNumber, Wparam, Lparam)) -> Result<Reply, End>)]
pub(super) fn call_window_proc_a(ctx: &mut Ctx<'_, '_, User>, (proc, hwnd, message, wparam, lparam): (Va, Hwnd, MessageNumber, Wparam, Lparam)) -> Result<Reply, End> {
    const API: &str = "CallWindowProcA";
    let wide = ctx.dll().local.classes.values().any(|class| class.proc_addr == proc.get() && matches!(class.encoding, Encoding::Wide));
    let target = window_proc_target(proc.get(), wide).map_err(|case| unsupported(API, case))?;
    Ok(Reply::Call(Callback { target, args: procedure_args(hwnd, message.0, Arg::Value(wparam.0), Arg::Value(lparam.0)), then: Then::Result }))
}

/// # 契約
/// - 拒む: NULL の手続き、A で登録したクラスの手続き (文字の変換を測っていない) なら `End`
/// - 後: 手続き `proc` を (hwnd, message, wparam, lparam) で呼び、その値を返す。最後のエラーを変えない (guest/wideclass.golden の call) @test(sake::guests wideclass::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って渡すだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (Va, Hwnd, MessageNumber, Wparam, Lparam)) -> Result<Reply, End>)]
pub(super) fn call_window_proc_w(ctx: &mut Ctx<'_, '_, User>, (proc, hwnd, message, wparam, lparam): (Va, Hwnd, MessageNumber, Wparam, Lparam)) -> Result<Reply, End> {
    const API: &str = "CallWindowProcW";
    if proc.get() == 0 {
        return Err(unsupported(API, User32Case::NullWindowProc));
    }
    if ctx.dll().local.classes.values().any(|class| class.proc_addr == proc.get() && matches!(class.encoding, Encoding::Ansi)) {
        return Err(unsupported(API, User32Case::OtherEncodingText));
    }
    Ok(Reply::Call(Callback { target: proc.get(), args: procedure_args(hwnd, message.0, Arg::Value(wparam.0), Arg::Value(lparam.0)), then: Then::Result }))
}

/// # 契約
/// - 拒む: HWND_BROADCAST、または [`posting`] の拒むメッセージなら `End`
/// - 後: [`LAST_MESSAGE`] を超える番号は INVALID_PARAMETER で FALSE。無効なウィンドウは INVALID_WINDOW_HANDLE で FALSE。[`posting`] が投函できないとしたメッセージはその最後のエラーで FALSE。そうでなければ持ち主のスレッド (0 なら呼んだスレッド) の列へ [`posting`] の wParam で積んで TRUE @test(sake::guests postsys::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 積んだ後で合図を送れずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hwnd, MessageNumber, Wparam, Lparam)) -> Result<Reply, End>)]
pub(super) fn post_message_a(ctx: &mut Ctx<'_, '_, User>, args: (Hwnd, MessageNumber, Wparam, Lparam)) -> Result<Reply, End> {
    post_message(ctx, (Encoding::Ansi, "PostMessageA"), args)
}

/// PostMessageA と PostMessageW の共通 (文字種 `encoding` と関数の名前 `api` はどちらか)。
///
/// # 契約
/// - 拒む: HWND_BROADCAST、または [`posting`] の拒むメッセージなら `End`
/// - 後: [`LAST_MESSAGE`] を超える番号は INVALID_PARAMETER で FALSE。無効なウィンドウは INVALID_WINDOW_HANDLE で FALSE。[`posting`] が投函できないとしたメッセージはその最後のエラーで FALSE。そうでなければ持ち主のスレッド (0 なら呼んだスレッド) の列へ [`posting`] の wParam で積んで TRUE @test(sake::guests postsys::the_default_host_matches_windows) @test(sake::guests msgwide::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 積んだ後で合図を送れずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (Encoding, &str), (Hwnd, MessageNumber, Wparam, Lparam)) -> Result<Reply, End>)]
pub(super) fn post_message(ctx: &mut Ctx<'_, '_, User>, (encoding, api): (Encoding, &'static str), (hwnd, message, wparam, lparam): (Hwnd, MessageNumber, Wparam, Lparam)) -> Result<Reply, End> {
    let at = ctx.at();
    if hwnd.0 == HWND_BROADCAST {
        return Err(unsupported(api, User32Case::Broadcast));
    }
    // 番号の範囲はウィンドウより先に、番号ごとの投函の可否は後に見る (guest/postsys.golden の gone)。
    if message.0 > LAST_MESSAGE {
        return ctx.fail(WinError::INVALID_PARAMETER, FALSE);
    }
    let owner = if hwnd.0 == 0 {
        at.thread
    } else {
        match window_or_fail(ctx, hwnd.0, FALSE)? {
            Ok(window) => window.thread,
            Err(reply) => return Ok(reply),
        }
    };
    // 投函されたキーは機器入力と違い、キーの状態を変えず、繰り返しをまとめない。
    let to = if hwnd.0 == 0 { PostTo::Thread } else { PostTo::Window };
    let wparam = match posting((encoding, ctx.core().code_page), to, message.0, wparam.0, lparam.0).map_err(|case| unsupported(api, case))? {
        Posting::Queued { wparam } => wparam,
        Posting::Dropped => return super::imewnd::missing(ctx, hwnd.0, TRUE),
        Posting::Failed(error) => return ctx.fail(error, FALSE),
    };
    let time = TickCount::at(ctx.now());
    let pt = ctx.dll().desktop.cursor;
    let (user, _, env) = ctx.parts();
    post(user, env, owner, Message { hwnd: hwnd.0, message: message.0, wparam, lparam: lparam.0, time, pt })?;
    Ok(Reply::Return(TRUE))
}

/// `PostThreadMessageA(idThread, Msg, wParam, lParam)`。
///
/// # 契約
/// - 拒む: [`post_thread_message`] の拒むもの
/// - 後: [`post_thread_message`] の A 版 @test(sake::guests queuestat::the_default_host_matches_windows) @test(sake::guests msgstate::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 投函した後で起こせずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (ThreadNumber, MessageNumber, Wparam, Lparam)) -> Result<Reply, End>)]
pub(super) fn post_thread_message_a(ctx: &mut Ctx<'_, '_, User>, args: (ThreadNumber, MessageNumber, Wparam, Lparam)) -> Result<Reply, End> {
    post_thread_message(ctx, (Encoding::Ansi, "PostThreadMessageA"), args)
}

/// PostThreadMessageA と PostThreadMessageW の共通 (文字種 `encoding` と関数の名前 `api` はどちらか)。
///
/// # 契約
/// - 拒む: 投函を測っていない番号、kome の失敗なら `End`
/// - 後: 番号の範囲を外れれば ERROR_INVALID_PARAMETER。捨てる番号は、スレッドが無くても ERROR_INVALID_WINDOW_HANDLE で TRUE。このプロセスの番号 `id` のスレッドが無いか、メッセージの列をまだ持たなければ ERROR_INVALID_THREAD_ID で FALSE。他は PostMessageA の NULL 宛てと同じ規則で、そのスレッドへ hwnd が NULL のメッセージを投函する @test(sake::guests queuestat::the_default_host_matches_windows) @test(sake::guests msgstate::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 投函した後で起こせずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (Encoding, &str), (ThreadNumber, MessageNumber, Wparam, Lparam)) -> Result<Reply, End>)]
pub(super) fn post_thread_message(ctx: &mut Ctx<'_, '_, User>, (encoding, api): (Encoding, &'static str), (id, message, wparam, lparam): (ThreadNumber, MessageNumber, Wparam, Lparam)) -> Result<Reply, End> {
    if message.0 > LAST_MESSAGE {
        return ctx.fail(WinError::INVALID_PARAMETER, FALSE);
    }
    let rule = posting((encoding, ctx.core().code_page), PostTo::Thread, message.0, wparam.0, lparam.0).map_err(|case| unsupported(api, case))?;
    if rule == Posting::Dropped {
        return super::imewnd::missing(ctx, 0, TRUE);
    }
    let Some(thread) = super::threadinfo::thread_with_queue(ctx, id.0) else {
        return ctx.fail(WinError::INVALID_THREAD_ID, FALSE);
    };
    let wparam = match rule {
        Posting::Queued { wparam } => wparam,
        Posting::Failed(error) => return ctx.fail(error, FALSE),
        Posting::Dropped => return Err(state("捨てる投函は先に答えた")),
    };
    let time = TickCount::at(ctx.now());
    let pt = ctx.dll().desktop.cursor;
    let (user, _, env) = ctx.parts();
    post(user, env, thread, Message { hwnd: 0, message: message.0, wparam, lparam: lparam.0, time, pt })?;
    Ok(Reply::Return(TRUE))
}

/// 呼んだスレッドの列に WM_QUIT の印 (`code`) を立て、合図を送って 0。
#[flux_rs::spec(fn(&mut Ctx<User>, (Number,)) -> Result<Reply, End>)]
pub(super) fn post_quit_message(ctx: &mut Ctx<'_, '_, User>, (code,): (Number,)) -> Result<Reply, End> {
    let at = ctx.at();
    ensure_queue_in(ctx, at.thread)?;
    let entry = queue(ctx.dll_mut(), at.thread)?;
    entry.post_quit(code.0);
    let wake = entry.wake;
    ctx.raise_signal(wake)?;
    Ok(Reply::Return(0))
}

/// 無効なウィンドウは INVALID_WINDOW_HANDLE で FALSE。そうでなければ (PM_REMOVE なら取り除いて) 取り出し、無ければ 0。
#[flux_rs::spec(fn(&mut Ctx<User>, (Va, Hwnd, MessageNumber, MessageNumber, Flags)) -> Result<Reply, End>)]
pub(crate) fn peek_message(ctx: &mut Ctx<'_, '_, User>, args: (Va, Hwnd, MessageNumber, MessageNumber, Flags)) -> Result<Reply, End> {
    peek_message_of(ctx, "PeekMessageA", args)
}

/// PeekMessageA と PeekMessageW の共通 (`api` はどちらか)。列に入る WM_CHAR は ASCII だけなので、文字の値も同じ。
///
/// # 契約
/// - 拒む: PM_QS_* の指定、または取り出せなければ `End`
/// - 後: 無効なウィンドウは INVALID_WINDOW_HANDLE で FALSE。そうでなければ (PM_REMOVE なら取り除いて) 取り出し、無ければ 0 @test(sake::guests msgwide::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 取り出す途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, &str, (Va, Hwnd, MessageNumber, MessageNumber, Flags)) -> Result<Reply, End>)]
pub(super) fn peek_message_of(ctx: &mut Ctx<'_, '_, User>, api: &'static str, (msg, hwnd, first, last, flags): (Va, Hwnd, MessageNumber, MessageNumber, Flags)) -> Result<Reply, End> {
    let at = ctx.at();
    if flags.0 & !(PM_REMOVE | PM_NOYIELD) != 0 {
        return Err(unsupported(api, User32Case::QueueStatusFilter));
    }
    let Some(target) = target(ctx, hwnd.0) else { return super::imewnd::missing(ctx, hwnd.0, FALSE) };
    let how = How::Peek { remove: flags.0 & PM_REMOVE != 0 };
    retrieve_with(ctx, at.thread, Retrieve::new(Out::Guest(msg), Filter::new(target, MessageRange { first: first.0, last: last.0 }), how))
}

/// 無効なウィンドウは INVALID_WINDOW_HANDLE で -1。そうでなければ取り出す (無ければ待つ)。
#[flux_rs::spec(fn(&mut Ctx<User>, (Va, Hwnd, MessageNumber, MessageNumber)) -> Result<Reply, End>)]
pub(super) fn get_message_a(ctx: &mut Ctx<'_, '_, User>, (msg, hwnd, first, last): (Va, Hwnd, MessageNumber, MessageNumber)) -> Result<Reply, End> {
    let at = ctx.at();
    let Some(target) = target(ctx, hwnd.0) else { return super::imewnd::missing(ctx, hwnd.0, u32::MAX) };
    retrieve(ctx, at.thread, Out::Guest(msg), Filter::new(target, MessageRange { first: first.0, last: last.0 }))
}

/// GetMessageA の取り出し (待ちが解けた後も)。
pub(crate) fn retrieve(ctx: &mut Ctx<'_, '_, User>, thread: ThreadId, out: Out, filter: Filter) -> Result<Reply, End> {
    retrieve_with(ctx, thread, Retrieve::new(out, filter, How::Get))
}

/// ゲストの番地 `msg` の MSG を読む。読めなければ、呼び出しの例外の答え。
#[flux_rs::spec(fn(&mut Ctx<User>, u32) -> Result<Result<Message, Reply>, End>)]
pub(super) fn read_msg(ctx: &mut Ctx<'_, '_, User>, msg: u32) -> Result<Result<Message, Reply>, End> {
    let at = ctx.at();
    let mut bytes = [0u8; Message::LEN];
    Ok(match abi::read_into(ctx.core().process, ctx.env(), Va::new(msg), &mut bytes).or_fault()? {
        Ok(()) => Ok(Message::from_bytes(&bytes)),
        Err(fault) => Err(Reply::Raise(access_violation(at.eip, fault))),
    })
}

/// 登録していない TIMERPROC の WM_TIMER、別のスレッドのウィンドウ、W 版のウィンドウへの文字を運ぶメッセージ、[`super::menu::set::rendering_lost`] の拒む WM_DWMNCRENDERINGCHANGED (0) は止まる。
/// TIMERPROC のある WM_TIMER はそれを呼ぶ。キャレットの点滅は反転して 0。hwnd が 0 なら 0。無効なウィンドウは INVALID_WINDOW_HANDLE で 0。そうでなければ手続きを呼び、その値を返す (WM_PAINT は [`super::paint::painted`] の後で、WM_DWMNCRENDERINGCHANGED (0) は枠を変えてから)。MSG を読めなければ access violation。
#[flux_rs::spec(fn(&mut Ctx<User>, (Va,)) -> Result<Reply, End>)]
pub(super) fn dispatch_message_a(ctx: &mut Ctx<'_, '_, User>, (msg,): (Va,)) -> Result<Reply, End> {
    dispatch_message(ctx, Encoding::Ansi, msg.get())
}

/// DispatchMessageA と DispatchMessageW の共通。
///
/// # 契約
/// - 拒む: 登録していない TIMERPROC の WM_TIMER、別のスレッドのウィンドウ、文字種の違うウィンドウへの文字を運ぶメッセージなら `End`
/// - 後: TIMERPROC のある WM_TIMER はそれを呼ぶ。hwnd が 0 なら 0。無効なウィンドウは INVALID_WINDOW_HANDLE で 0。そうでなければ手続きを呼び、その値を返す。MSG を読めなければ access violation @test(sake::guests msgwide::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Encoding, u32) -> Result<Reply, End>)]
pub(super) fn dispatch_message(ctx: &mut Ctx<'_, '_, User>, encoding: Encoding, msg: u32) -> Result<Reply, End> {
    match read_msg(ctx, msg)? {
        Ok(message) => dispatch(ctx, message, Dispatcher::Guest(encoding)),
        Err(reply) => Ok(reply),
    }
}

/// メッセージを配った者。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Dispatcher {
    /// ゲストの DispatchMessageA か DispatchMessageW。
    #[save(1)]
    Guest(#[save(1)] Encoding),
    /// モーダルのダイアログのメッセージの輪。
    #[save(2)]
    Dialog(#[save(1)] Hwnd),
    /// 開いたメニューの追跡の輪。
    #[save(3)]
    Menu,
}

impl Dispatcher {
    /// WM_PAINT でないメッセージの手続きが戻った後の続き。
    ///
    /// # 契約
    /// - 後: DispatchMessage は手続きの結果を返し、ダイアログの輪は次のメッセージへ進む @test(sake::guests dxmenu::the_default_host_matches_windows)
    pub(super) fn then(self) -> Then {
        match self {
            Dispatcher::Guest(_) => Then::Result,
            Dispatcher::Dialog(hwnd) => UserThen::Dialog { hwnd, step: DialogStep::Dispatched }.then(),
            Dispatcher::Menu => UserThen::MenuLoop.then(),
        }
    }

    /// 配る関数の文字種。
    ///
    /// # 契約
    /// - 後: ゲストが呼んだ関数の文字種。ダイアログの輪 (DialogBoxParamA) は ANSI @test(sake::guests msgwide::the_default_host_matches_windows) @test(sake::guests dxmenu::the_default_host_matches_windows)
    const fn encoding(self) -> Encoding {
        match self {
            Dispatcher::Guest(encoding) => encoding,
            Dispatcher::Dialog(_) | Dispatcher::Menu => Encoding::Ansi,
        }
    }
}

/// メッセージ `message` を `caller` の代わりに宛先の手続きへ送る。
///
/// # 契約
/// - 拒む: 登録していない TIMERPROC の WM_TIMER、別のスレッドのウィンドウ、文字種の違うウィンドウへの文字を運ぶメッセージなら `End`
/// - 後: [`dispatch_message`] の、メッセージを読んだ後の処理 @test(sake::guests dxmenu::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
pub(super) fn dispatch(ctx: &mut Ctx<'_, '_, User>, Message { hwnd, message, wparam, lparam, time: _, pt: _ }: Message, caller: Dispatcher) -> Result<Reply, End> {
    let at = ctx.at();
    let encoding = caller.encoding();
    let api = encoding.pick("DispatchMessageA", "DispatchMessageW");
    if message == WM_TIMER && lparam != 0 {
        let registered = ctx.dll().timers.iter().any(|timer| timer.thread == at.thread && timer.hwnd == hwnd && timer.id == wparam && timer.proc_addr == lparam);
        if !registered {
            return Err(unsupported(api, User32Case::TimerWithoutProc));
        }
        let now = TickCount::at(ctx.now()).get();
        let args = [hwnd, WM_TIMER, wparam, now].map(Arg::Value).to_vec();
        // 手続きの EAX をそのまま返す (TIMERPROC は値を返さない型だが、Windows 実機はそうする)。
        return Ok(Reply::Call(Callback { target: lparam, args, then: caller.then() }));
    }
    if super::control::caret::blinks(message, wparam, lparam) {
        super::control::caret::blink(ctx, Hwnd(hwnd))?;
        return Ok(Reply::Return(0));
    }
    if hwnd == 0 {
        return Ok(Reply::Return(0));
    }
    let window = match window_or_fail(ctx, hwnd, 0)? {
        Ok(window) => window,
        Err(reply) => return Ok(reply),
    };
    if window.thread != at.thread {
        return Err(unsupported(api, User32Case::MessageToOtherThreadWindow));
    }
    super::wintext::same_encoding(ctx, api, encoding, Hwnd(hwnd), message)?;
    if (message, wparam) == (super::defproc::WM_DWMNCRENDERINGCHANGED, 0) {
        return super::menu::set::rendering_lost(ctx, api, Hwnd(hwnd), caller);
    }
    let then = if message == super::retrieve::WM_PAINT { UserThen::Painted { hwnd: Hwnd(hwnd), sender: PaintSender::Dispatch(caller) }.then() } else { caller.then() };
    send(ctx, Hwnd(hwnd), message, Arg::Value(wparam), Arg::Value(lparam), then)
}

/// 置いたタイマに SetTimer が返す値。
///
/// Windows 実機 (guest/timerzero.golden): ウィンドウのタイマの番号 0 は番号 0 のまま置き (WM_TIMER の wParam は 0)、
/// SetTimer は 1 を返す。他のウィンドウのタイマはその番号、スレッドのタイマは作った番号。
///
/// # 契約
/// - 後: ウィンドウのタイマ (`hwnd` が 0 でない) の番号 0 は 1、他は `id` @test(sake::guests timerzero::the_default_host_matches_windows) @kani(user_timer_reply)
///
/// 篩型で絞らない: ハンドルと番号はどの値でも (0 かを見るだけ)
#[must_use]
pub(super) const fn timer_reply(hwnd: u32, id: u32) -> u32 {
    if hwnd != 0 && id == 0 { 1 } else { id }
}

/// # 契約
/// - 拒む: 別のスレッドのウィンドウ、またはタイマを覚えられなければ `End`
/// - 後: 無効なウィンドウは INVALID_WINDOW_HANDLE で 0。そうでなければタイマを置いて (同じ番号は置き直して) その番号。ウィンドウのタイマの番号 0 は番号 0 のまま置いて 1 を返す (Windows 実機) @test(sake::guests timerzero::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hwnd, TimerNumber, Millis, Va)) -> Result<Reply, End>)]
pub(super) fn set_timer(ctx: &mut Ctx<'_, '_, User>, (hwnd, id, elapse, proc_addr): (Hwnd, TimerNumber, Millis, Va)) -> Result<Reply, End> {
    let at = ctx.at();
    const API: &str = "SetTimer";
    if hwnd.0 != 0 {
        let window = match window_or_fail(ctx, hwnd.0, 0)? {
            Ok(window) => window,
            Err(reply) => return Ok(reply),
        };
        if window.thread != at.thread {
            return Err(unsupported(API, User32Case::OtherThreadWindowTimer));
        }
    }
    let now = ctx.now();
    let id = ctx.dll_mut().set_timer(at.thread, hwnd, id.0, Setting { millis: elapse.0, proc_addr: proc_addr.get() }, now).ok_or(End::Limit(kome::Resource::HostMemory))?;
    Ok(Reply::Return(timer_reply(hwnd.0, id)))
}

/// 無効なウィンドウは INVALID_WINDOW_HANDLE で FALSE。タイマがあれば消して TRUE、無ければ最後のエラーを変えずに FALSE。
#[flux_rs::spec(fn(&mut Ctx<User>, (Hwnd, TimerNumber)) -> Result<Reply, End>)]
pub(super) fn kill_timer(ctx: &mut Ctx<'_, '_, User>, (hwnd, id): (Hwnd, TimerNumber)) -> Result<Reply, End> {
    let at = ctx.at();
    if hwnd.0 != 0
        && let Err(reply) = window_or_fail(ctx, hwnd.0, FALSE)?
    {
        return Ok(reply);
    }
    let now = ctx.now();
    let user = ctx.dll_mut();
    if user.leaves_timer_mark(at.thread, hwnd.0, id.0, now) {
        super::msg::queue(user, at.thread)?.timer_left();
    }
    // 無いタイマでは FALSE を返し、最後のエラーは変えない (Windows 実機)。
    Ok(Reply::Return(if ctx.dll_mut().kill_timer(at.thread, hwnd, id.0) { TRUE } else { FALSE }))
}
