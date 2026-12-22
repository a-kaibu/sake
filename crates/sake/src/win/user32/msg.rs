//! メッセージとタイマの関数: 送る (手続きを直に呼ぶ)、投函する、取り出す (待つ)、配る、タイマ。

use crate::win::cases::User32Case;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::user32::User;
use crate::win::abi::{self, Guest};
use kome::{SignalMode, SignalOp, SignalSpec, ThreadId};

use super::dialog::DialogStep;
use super::paint::PaintSender;
use super::api::{send, window_or_fail};
use super::postable::{LAST_MESSAGE, PostTo, Posting, posting};
use super::retrieve::{How, Out, Retrieve, retrieve_with};
use super::{Encoding, Filter, Hwnd, Message, Queue, Target, TickCount, WM_TIMER};
use crate::end::{End, or_limit};

use crate::guest::Va;
use crate::win::api::{FALSE, TRUE, unsupported};
use crate::win::callback::{Arg, Callback, Then};
use crate::win::{Env, Reply, access_violation, state};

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
///
/// # 契約
/// - 拒む: 列が無ければ `End` (先に [`ensure_queue`] で作る)
/// - 後: `thread` のメッセージの列を貸す
/// - 変える: user.queues
/// - 失敗: 何も変えない
pub(crate) fn queue(user: &mut User, thread: ThreadId) -> Result<&mut Queue, End> {
    user.queues.get_mut(&thread).ok_or(state("メッセージの列が無い"))
}

/// `thread` の列へ積み、待っている GetMessageA へ知らせる。
///
/// # 契約
/// - 拒む: 列を作れない、または合図を送れなければ `End`
/// - 後: `thread` の列の投函へ積み、待っている GetMessageA へ `thread` のプロセスから合図を送る (別のプロセスのスレッドへも、guest/childproc.golden の proc.0x00000001)
/// - 変える: env, user
/// - 失敗: 変えうる env, user — 積んだ後で合図を送れずに止まる
/// - 順序: 積んでから合図を送る
pub(crate) fn post(user: &mut User, env: &mut Env<'_>, thread: ThreadId, message: Message) -> Result<(), End> {
    ensure_queue(user, env, thread)?;
    let entry = queue(user, thread)?;
    entry.post(message);
    let wake = entry.wake;
    signal_from(env, thread, wake)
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
///
/// # 契約
/// - 拒む: 無効なウィンドウなら `None`
/// - 後: GetMessageA・PeekMessageA の hwnd の選び方 (0 は全て、-1 はスレッドだけ、他はそのウィンドウ)
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&Ctx<User>, u32) -> Option<Target>)]
fn target(ctx: &Ctx<'_, '_, User>, hwnd: u32) -> Option<Target> {
    match hwnd {
        0 => Some(Target::Any),
        THREAD_ONLY => Some(Target::Thread),
        hwnd => ctx.dll().window(hwnd).map(|_| Target::Window(Hwnd(hwnd))),
    }
}

/// # 契約
/// - 拒む: HWND_BROADCAST なら `End`。別のスレッドのウィンドウは [`super::sent::send_to_other_thread`] の、既定の IME のウィンドウは [`super::ime::control`] の拒むもの
/// - 後: 既定の IME のウィンドウは [`super::ime::control`]。無効なウィンドウは INVALID_WINDOW_HANDLE で 0。別のスレッドのウィンドウはそのスレッドが手続きを呼んだ答えまで待つ
///   (guest/childproc.golden の proc.0x00000000)。そうでなければ手続きを呼び、その値を返す
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn send_message_a(ctx: &mut Ctx<'_, '_, User>, args: (u32, u32, u32, u32)) -> Result<Reply, End> {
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
#[flux_rs::spec(fn(&mut Ctx<User>, Encoding, (u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn send_message(ctx: &mut Ctx<'_, '_, User>, encoding: Encoding, (hwnd, message, wparam, lparam): (u32, u32, u32, u32)) -> Result<Reply, End> {
    let api = encoding.pick("SendMessageA", "SendMessageW");
    if hwnd == HWND_BROADCAST {
        return Err(unsupported(api, User32Case::Broadcast));
    }
    if super::imewnd::is_own(ctx, hwnd)? {
        return super::imewnd::sent(ctx, (message, wparam, lparam));
    }
    let thread = ctx.thread();
    let window = match window_or_fail(ctx, hwnd, 0)? {
        Ok(window) => window,
        Err(reply) => return Ok(reply),
    };
    let owner = window.thread;
    super::wintext::same_encoding(ctx, api, encoding, Hwnd(hwnd), message)?;
    if owner != thread {
        return super::sent::send_to_other_thread(ctx, api, owner, Hwnd(hwnd), message, wparam, lparam);
    }
    send(ctx, Hwnd(hwnd), message, Arg::Value(wparam), Arg::Value(lparam), Then::Result)
}

/// `SendNotifyMessageA(hwnd, message, wparam, lparam)`。
///
/// # 契約
/// - 拒む: HWND_BROADCAST、無いウィンドウ (測っていない)、[`super::sent::notify_other_thread`] の拒むものは `Unsupported`
/// - 後: 同じスレッドのウィンドウは手続きをその場で呼んで TRUE、別のスレッドの
///   ウィンドウは [`super::sent::notify_other_thread`]。どちらも最後のエラーを変えない (guest/notify.golden) @test(sake::guests notify::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 手続きを呼ぶか段を積む途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn send_notify_message_a(ctx: &mut Ctx<'_, '_, User>, (hwnd, message, wparam, lparam): (u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "SendNotifyMessageA";
    if hwnd == HWND_BROADCAST {
        return Err(unsupported(API, User32Case::Broadcast));
    }
    // 無いウィンドウへの知らせは測っていない。
    let owner = ctx.dll().window(hwnd).map(|window| window.thread).ok_or(unsupported(API, User32Case::MissingWindow))?;
    super::wintext::same_encoding(ctx, API, super::Encoding::Ansi, Hwnd(hwnd), message)?;
    if owner != ctx.at().thread {
        return super::sent::notify_other_thread(ctx, API, owner, Hwnd(hwnd), message, wparam, lparam);
    }
    send(ctx, Hwnd(hwnd), message, Arg::Value(wparam), Arg::Value(lparam), Then::Value(TRUE))
}

/// CallWindowProcA が呼ぶ番地: 手続き `proc` (`wide` は W で登録したクラスの手続きか)。
///
/// # 契約
/// - 拒む: NULL は `NullWindowProc`、W のクラスの手続きは `WideClass` (どちらも Windows で測っていない) @kani(user_window_proc_target)
/// - 後: 他は `proc` そのもの @test(sake::guests ovlstatic::the_default_host_matches_windows) @kani(user_window_proc_target)
///
/// 篩型で絞らない: 番地はどの値でも (比べて写すだけ)
#[flux_rs::spec(fn(u32, bool) -> Result<u32, User32Case>)]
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
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn call_window_proc_a(ctx: &mut Ctx<'_, '_, User>, (proc, hwnd, message, wparam, lparam): (u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "CallWindowProcA";
    let wide = ctx.dll().local.classes.values().any(|class| class.proc_addr == proc && matches!(class.encoding, Encoding::Wide));
    let target = window_proc_target(proc, wide).map_err(|case| unsupported(API, case))?;
    Ok(Reply::Call(Callback { target, args: vec![Arg::Value(hwnd), Arg::Value(message), Arg::Value(wparam), Arg::Value(lparam)], then: Then::Result }))
}

/// # 契約
/// - 拒む: HWND_BROADCAST、または [`posting`] の拒むメッセージなら `End`
/// - 後: [`LAST_MESSAGE`] を超える番号は INVALID_PARAMETER で FALSE。無効なウィンドウは INVALID_WINDOW_HANDLE で FALSE。[`posting`] が投函できないとしたメッセージはその最後のエラーで FALSE。そうでなければ持ち主のスレッド (0 なら呼んだスレッド) の列へ [`posting`] の wParam で積んで TRUE @test(sake::guests postsys::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 積んだ後で合図を送れずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn post_message_a(ctx: &mut Ctx<'_, '_, User>, args: (u32, u32, u32, u32)) -> Result<Reply, End> {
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
#[flux_rs::spec(fn(&mut Ctx<User>, (Encoding, &str), (u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn post_message(ctx: &mut Ctx<'_, '_, User>, (encoding, api): (Encoding, &'static str), (hwnd, message, wparam, lparam): (u32, u32, u32, u32)) -> Result<Reply, End> {
    let at = ctx.at();
    if hwnd == HWND_BROADCAST {
        return Err(unsupported(api, User32Case::Broadcast));
    }
    // 番号の範囲はウィンドウより先に、番号ごとの投函の可否は後に見る (guest/postsys.golden の gone)。
    if message > LAST_MESSAGE {
        return ctx.fail(WinError::INVALID_PARAMETER, FALSE);
    }
    let owner = if hwnd == 0 {
        at.thread
    } else {
        match window_or_fail(ctx, hwnd, FALSE)? {
            Ok(window) => window.thread,
            Err(reply) => return Ok(reply),
        }
    };
    // 投函されたキーは機器入力と違い、キーの状態を変えず、繰り返しをまとめない。
    let to = if hwnd == 0 { PostTo::Thread } else { PostTo::Window };
    let wparam = match posting((encoding, ctx.core().code_page), to, message, wparam, lparam).map_err(|case| unsupported(api, case))? {
        Posting::Queued { wparam } => wparam,
        Posting::Dropped => return super::imewnd::missing(ctx, hwnd, TRUE),
        Posting::Failed(error) => return ctx.fail(error, FALSE),
    };
    let time = TickCount::at(ctx.now());
    let pt = ctx.dll().desktop.cursor;
    let (user, _, env) = ctx.parts();
    post(user, env, owner, Message { hwnd, message, wparam, lparam, time, pt })?;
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
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn post_thread_message_a(ctx: &mut Ctx<'_, '_, User>, args: (u32, u32, u32, u32)) -> Result<Reply, End> {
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
#[flux_rs::spec(fn(&mut Ctx<User>, (Encoding, &str), (u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn post_thread_message(ctx: &mut Ctx<'_, '_, User>, (encoding, api): (Encoding, &'static str), (id, message, wparam, lparam): (u32, u32, u32, u32)) -> Result<Reply, End> {
    if message > LAST_MESSAGE {
        return ctx.fail(WinError::INVALID_PARAMETER, FALSE);
    }
    let rule = posting((encoding, ctx.core().code_page), PostTo::Thread, message, wparam, lparam).map_err(|case| unsupported(api, case))?;
    if rule == Posting::Dropped {
        return super::imewnd::missing(ctx, 0, TRUE);
    }
    let Some(thread) = super::threadinfo::thread_with_queue(ctx, id) else {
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
    post(user, env, thread, Message { hwnd: 0, message, wparam, lparam, time, pt })?;
    Ok(Reply::Return(TRUE))
}

/// # 契約
/// - 拒む: 列を作れない、または合図を送れなければ `End`
/// - 後: 呼んだスレッドの列に WM_QUIT の印 (`code`) を立て、合図を送って 0
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 印を立てた後で合図を送れずに止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32,)) -> Result<Reply, End>)]
pub(super) fn post_quit_message(ctx: &mut Ctx<'_, '_, User>, (code,): (u32,)) -> Result<Reply, End> {
    let at = ctx.at();
    ensure_queue_in(ctx, at.thread)?;
    let entry = queue(ctx.dll_mut(), at.thread)?;
    entry.post_quit(code);
    let wake = entry.wake;
    ctx.raise_signal(wake)?;
    Ok(Reply::Return(0))
}

/// # 契約
/// - 拒む: PM_QS_* の指定、または取り出せなければ `End`
/// - 後: 無効なウィンドウは INVALID_WINDOW_HANDLE で FALSE。そうでなければ (PM_REMOVE なら取り除いて) 取り出し、無ければ 0
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 取り出す途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(in crate::win) fn peek_message(ctx: &mut Ctx<'_, '_, User>, args: (u32, u32, u32, u32, u32)) -> Result<Reply, End> {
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
#[flux_rs::spec(fn(&mut Ctx<User>, &str, (u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn peek_message_of(ctx: &mut Ctx<'_, '_, User>, api: &'static str, (msg, hwnd, first, last, flags): (u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    let at = ctx.at();
    if flags & !(PM_REMOVE | PM_NOYIELD) != 0 {
        return Err(unsupported(api, User32Case::QueueStatusFilter));
    }
    let Some(target) = target(ctx, hwnd) else { return super::imewnd::missing(ctx, hwnd, FALSE) };
    let how = How::Peek { remove: flags & PM_REMOVE != 0 };
    retrieve_with(ctx, at.thread, Retrieve::new(Out::Guest(Va::new(msg)), Filter::new(target, first, last), how))
}

/// # 契約
/// - 拒む: 取り出せなければ `End`
/// - 後: 無効なウィンドウは INVALID_WINDOW_HANDLE で -1。そうでなければ取り出す (無ければ待つ)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 取り出す途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn get_message_a(ctx: &mut Ctx<'_, '_, User>, (msg, hwnd, first, last): (u32, u32, u32, u32)) -> Result<Reply, End> {
    let at = ctx.at();
    let Some(target) = target(ctx, hwnd) else { return super::imewnd::missing(ctx, hwnd, u32::MAX) };
    retrieve(ctx, at.thread, Out::Guest(Va::new(msg)), Filter::new(target, first, last))
}

/// GetMessageA の取り出し (待ちが解けた後も)。
///
/// # 契約
/// - 拒む: 取り出せなければ `End`
/// - 後: GetMessageA の取り出し (待ちが解けた後も)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 取り出す途中で止まる
pub(crate) fn retrieve(ctx: &mut Ctx<'_, '_, User>, thread: ThreadId, out: Out, filter: Filter) -> Result<Reply, End> {
    retrieve_with(ctx, thread, Retrieve::new(out, filter, How::Get))
}

/// ゲストの番地 `msg` の MSG を読む。読めなければ、呼び出しの例外の答え。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: ゲストの番地 `msg` の MSG。読めなければ access violation の答え
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために `Env::mem` で書き換えられる形で借りる。ゲストの状態は変えない
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, u32) -> Result<Result<Message, Reply>, End>)]
pub(super) fn read_msg(ctx: &mut Ctx<'_, '_, User>, msg: u32) -> Result<Result<Message, Reply>, End> {
    let at = ctx.at();
    let mut bytes = [0u8; Message::LEN];
    Ok(match abi::read_into(ctx.core().process, ctx.env(), Va::new(msg), &mut bytes).or_fault()? {
        Ok(()) => Ok(Message::from_bytes(&bytes)),
        Err(fault) => Err(Reply::Raise(access_violation(at.eip, fault))),
    })
}

/// # 契約
/// - 拒む: 登録していない TIMERPROC の WM_TIMER、別のスレッドのウィンドウ、W 版のウィンドウへの文字を運ぶメッセージ、または [`super::menu::set::rendering_lost`] の拒む WM_DWMNCRENDERINGCHANGED (0) なら `End`
/// - 後: TIMERPROC のある WM_TIMER はそれを呼ぶ。hwnd が 0 なら 0。無効なウィンドウは INVALID_WINDOW_HANDLE で 0。そうでなければ手続きを呼び、その値を返す (WM_PAINT は [`super::paint::painted`] の後で、WM_DWMNCRENDERINGCHANGED (0) は枠を変えてから)。MSG を読めなければ access violation
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32,)) -> Result<Reply, End>)]
pub(super) fn dispatch_message_a(ctx: &mut Ctx<'_, '_, User>, (msg,): (u32,)) -> Result<Reply, End> {
    dispatch_message(ctx, Encoding::Ansi, msg)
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
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dispatcher {
    /// ゲストの DispatchMessageA か DispatchMessageW。
    Guest(Encoding),
    /// モーダルのダイアログのメッセージの輪。
    Dialog(Hwnd),
}

impl Dispatcher {
    /// WM_PAINT でないメッセージの手続きが戻った後の続き。
    ///
    /// # 契約
    /// - 後: DispatchMessage は手続きの結果を返し、ダイアログの輪は次のメッセージへ進む @test(sake::guests dxmenu::the_default_host_matches_windows)
    pub(super) const fn then(self) -> Then {
        match self {
            Dispatcher::Guest(_) => Then::Result,
            Dispatcher::Dialog(hwnd) => Then::Dialog { hwnd, step: DialogStep::Dispatched },
        }
    }

    /// 配る関数の文字種。
    ///
    /// # 契約
    /// - 後: ゲストが呼んだ関数の文字種。ダイアログの輪 (DialogBoxParamA) は ANSI @test(sake::guests msgwide::the_default_host_matches_windows) @test(sake::guests dxmenu::the_default_host_matches_windows)
    const fn encoding(self) -> Encoding {
        match self {
            Dispatcher::Guest(encoding) => encoding,
            Dispatcher::Dialog(_) => Encoding::Ansi,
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
    let then = if message == super::retrieve::WM_PAINT { Then::Painted { hwnd: Hwnd(hwnd), sender: PaintSender::Dispatch(caller) } } else { caller.then() };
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
#[flux_rs::sig(fn(u32, u32) -> u32)]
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
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn set_timer(ctx: &mut Ctx<'_, '_, User>, (hwnd, id, elapse, proc_addr): (u32, u32, u32, u32)) -> Result<Reply, End> {
    let at = ctx.at();
    const API: &str = "SetTimer";
    if hwnd != 0 {
        let window = match window_or_fail(ctx, hwnd, 0)? {
            Ok(window) => window,
            Err(reply) => return Ok(reply),
        };
        if window.thread != at.thread {
            return Err(unsupported(API, User32Case::OtherThreadWindowTimer));
        }
    }
    let now = ctx.now();
    let id = ctx.dll_mut().set_timer(at.thread, hwnd, id, elapse, proc_addr, now).ok_or(End::Limit(kome::Resource::HostMemory))?;
    Ok(Reply::Return(timer_reply(hwnd, id)))
}

/// # 契約
/// - 拒む: 最後のエラーを書けなければ `End`
/// - 後: 無効なウィンドウは INVALID_WINDOW_HANDLE で FALSE。タイマがあれば消して TRUE、無ければ最後のエラーを変えずに FALSE
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32)) -> Result<Reply, End>)]
pub(super) fn kill_timer(ctx: &mut Ctx<'_, '_, User>, (hwnd, id): (u32, u32)) -> Result<Reply, End> {
    let at = ctx.at();
    if hwnd != 0
        && let Err(reply) = window_or_fail(ctx, hwnd, FALSE)?
    {
        return Ok(reply);
    }
    // 無いタイマでは FALSE を返し、最後のエラーは変えない (Windows 実機)。
    Ok(Reply::Return(if ctx.dll_mut().kill_timer(at.thread, hwnd, id) { TRUE } else { FALSE }))
}
