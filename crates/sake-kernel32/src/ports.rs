//! 完了ポート (kernel32 の `CreateIoCompletionPort`・`GetQueuedCompletionStatus`・`GetQueuedCompletionStatusEx`・
//! `PostQueuedCompletionStatus`)。
//!
//! ポートは知らせの列と、待つスレッドの積み重ね (後から待ったものを先に起こす) と、知らせを受けて動いているスレッドの数を持つ。
//! 動いている数が作った時の上限に届いている間は知らせを渡さず、受けたスレッドが別のことを待つと次のスレッドへ渡す (Windows 実機:
//! guest/iocp.golden の woken・limit)。起こすのには、番地ごとの列 ([`super::park`]) と同じスレッドごとの合図を使う。

#[cfg(kani)]
mod proofs;

use sake::win::args::{Bool32, DataLength, Millis, Number};
use kome::{SignalMode, SignalSpec, WaitMode, WaitStart};
use sake::end::{End, or_limit};
use sake::guest::Va;
use sake::win::api::{Api, FALSE, TRUE, api};
use sake::win::ctx::Ctx;
use sake::win::error::{INVALID_HANDLE_VALUE, WinError};
use sake::win::handles::{Handle, Object};
use sake::win::kernel32::{Kernel32, park};
use sake::win::kernel32::apc::Delivered;
use crate::apc::listen;
use sake::win::kernel32::affinity::PROCESSORS;
use sake::win::kernel32::overlapped::Status;
use crate::overlapped::Unbound;
use sake::win::kernel32::pipe::EndKey;
use sake::svc::files::FileKey;
use sake::win::kernel32::wait::deadline_after;
use sake::win::{Pending, Reply};
use sake::win::kernel32::ports::{Binding, Packet, PortKey, Refusal, Want, deliver, post, refuse, show, wake, woken_by};

/// 関数の表。
pub static APIS: [Api; 4] = [
    api!(Kernel32, "CreateIoCompletionPort", create_io_completion_port),
    api!(Kernel32, "GetQueuedCompletionStatus", get_queued_completion_status),
    api!(Kernel32, "GetQueuedCompletionStatusEx", get_queued_completion_status_ex),
    api!(Kernel32, "PostQueuedCompletionStatus", post_queued_completion_status),
];

/// 作る時に渡した上限 `threads` の、同時に動かす数。
///
/// # 契約
/// - 後: 0 ならゲストに見せる CPU の数、他はそのまま @kani(port_releases) @test(sake::guests iocp::the_default_host_matches_windows)
///
/// 篩型で絞らない: 数はゲストの値で、u32 の全ての値をとる
const fn limit_of(threads: u32) -> u32 {
    if threads == 0 { PROCESSORS.count_ones() } else { threads }
}

/// ハンドル `handle` の指すポート。
///
/// # 契約
/// - 拒む: ポートでないものと無いハンドルは `None`
/// - 後: ポートの鍵 @test(sake::guests iocp::the_default_host_matches_windows)
///
/// 篩型で絞らない: ハンドルはゲストの値で、u32 の全ての値をとる
fn port_of(ctx: &Ctx<'_, '_, Kernel32>, handle: u32) -> Option<PortKey> {
    match ctx.core().handles.get(Handle(handle)) {
        Some(Object::Port(port)) => Some(port),
        Some(_) | None => None,
    }
}

/// `CreateIoCompletionPort(ファイル, ポート, 値, 上限)`。
///
/// # 契約
/// - 拒む: [`overlapped::file_of`] の拒むもの。ハンドルか合図が尽きれば `Limit`
/// - 後: ファイルが INVALID_HANDLE_VALUE なら新しいポート (ポートを渡せば ERROR_INVALID_PARAMETER)。他はファイルでないものを ERROR_INVALID_HANDLE、FILE_FLAG_OVERLAPPED でないか、もう結んだファイルを ERROR_INVALID_PARAMETER、ポートでないものを ERROR_INVALID_HANDLE で 0 とし、ファイルを渡したポートか新しいポートに結んでそのハンドルを返す。成功しても最後のエラーは変えない @test(sake::guests iocp::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ポートを作った後でハンドルが尽きて止まる
/// - 順序: ファイルを確かめてからポートを確かめる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Handle, Handle, Number, Number)) -> Result<Reply, End>)]
fn create_io_completion_port(ctx: &mut Ctx<'_, '_, Kernel32>, (file, port, key, threads): (Handle, Handle, Number, Number)) -> Result<Reply, End> {
    if file.0 == INVALID_HANDLE_VALUE {
        if port.0 != 0 {
            return ctx.fail(WinError::INVALID_PARAMETER, 0);
        }
        let (handle, _) = create(ctx, threads.0)?;
        return Ok(Reply::Return(handle.0));
    }
    let bound = match ctx.core().handles.get(file) {
        Some(Object::Pipe(end)) => Bindee::Pipe(end),
        _ => match crate::overlapped::file_of(ctx, "CreateIoCompletionPort", file.0)? {
            Some(key) => Bindee::File(key),
            None => return ctx.fail(WinError::INVALID_HANDLE, 0),
        },
    };
    let able = match bound {
        Bindee::Pipe(end) => crate::pipe::later::bindable(ctx, end)?,
        Bindee::File(key) => crate::overlapped::bindable(ctx, key),
    };
    match able {
        Ok(()) => {}
        Err(Unbound::Synchronous | Unbound::Bound) => return ctx.fail(WinError::INVALID_PARAMETER, 0),
    }
    let (handle, port) = if port.0 == 0 {
        create(ctx, threads.0)?
    } else {
        let Some(known) = port_of(ctx, port.0) else { return ctx.fail(WinError::INVALID_HANDLE, 0) };
        (port, known)
    };
    let binding = Binding { port, key: key.0 };
    match bound {
        Bindee::Pipe(end) => crate::pipe::later::bind(ctx, end, binding),
        Bindee::File(file) => crate::overlapped::bind(ctx, file, binding),
    }
    Ok(Reply::Return(handle.0))
}

/// ポートに結ぶもの。
#[derive(Clone, Copy)]
enum Bindee {
    File(FileKey),
    Pipe(EndKey),
}

/// 新しいポートとそのハンドルを作る。
///
/// # 契約
/// - 拒む: 合図かハンドルが尽きれば `Limit`
/// - 後: 上限が [`limit_of`] の空のポートとそのハンドル @test(sake::guests iocp::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ハンドルが尽きれば、作ったポートが残ったまま止まる (止まった実行は再開しない)
///
/// 篩型で絞らない: 上限はゲストの値で、u32 の全ての値をとる
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, u32) -> Result<(Handle, PortKey), End>)]
fn create(ctx: &mut Ctx<'_, '_, Kernel32>, threads: u32) -> Result<(Handle, PortKey), End> {
    let process = ctx.process();
    let made = or_limit(ctx.env().kernel.create_object(process, SignalSpec::new(SignalMode::Keep, 1)))?;
    let ready = made.map_err(End::Limit)?;
    let port = ctx.dll_mut().ports.insert(limit_of(threads), ready);
    let handle = ctx.parts().1.handles.insert(Object::Port(port)).ok_or(End::Limit(kome::Resource::HostMemory))?;
    Ok((handle, port))
}

/// `PostQueuedCompletionStatus(ポート, 転送量, 値, OVERLAPPED)`。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: ポートでなければ ERROR_INVALID_HANDLE で FALSE。他は渡された値のままの知らせを積み、最後のエラーを変えずに TRUE @test(sake::guests iocp::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 積んだ後で起こせずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Handle, Number, Number, Va)) -> Result<Reply, End>)]
fn post_queued_completion_status(ctx: &mut Ctx<'_, '_, Kernel32>, (port, count, key, overlapped): (Handle, Number, Number, Va)) -> Result<Reply, End> {
    let Some(port) = port_of(ctx, port.0) else { return ctx.fail(WinError::INVALID_HANDLE, FALSE) };
    post(ctx, port, Packet { key: key.0, overlapped: overlapped.get(), status: Status::Success, count: count.0 })?;
    Ok(Reply::Return(TRUE))
}

/// `GetQueuedCompletionStatus(ポート, 転送量, 値, OVERLAPPED, ミリ秒)`。
///
/// # 契約
/// - 拒む: [`receive`] の拒むもの
/// - 後: [`receive`] の答え @test(sake::guests iocp::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`receive`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Handle, Va, Va, Va, Millis)) -> Result<Reply, End>)]
fn get_queued_completion_status(ctx: &mut Ctx<'_, '_, Kernel32>, (port, count, key, overlapped, millis): (Handle, Va, Va, Va, Millis)) -> Result<Reply, End> {
    receive(ctx, port.0, Want::One { count, key, overlapped }, (millis.0, Bool32(FALSE)))
}

/// `GetQueuedCompletionStatusEx(ポート, 並び, 長さ, 受けた数, ミリ秒, 警告可能)`。
///
/// # 契約
/// - 拒む: [`receive`] の拒むもの
/// - 後: 長さ 0 は ERROR_INVALID_PARAMETER で FALSE (受けた数は書かない)。他は [`receive`] の答え @test(sake::guests iocp::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`receive`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Handle, Va, DataLength, Va, Millis, Bool32)) -> Result<Reply, End>)]
fn get_queued_completion_status_ex(ctx: &mut Ctx<'_, '_, Kernel32>, (port, entries, room, removed, millis, alertable): (Handle, Va, DataLength, Va, Millis, Bool32)) -> Result<Reply, End> {
    if room.0 == 0 {
        return ctx.fail(WinError::INVALID_PARAMETER, FALSE);
    }
    receive(ctx, port.0, Want::Many { entries, room: room.0, removed }, (millis.0, alertable))
}

/// ポート `handle` の知らせを受けるか、`millis` ミリ秒まで待つ。
///
/// # 契約
/// - 拒む: 起こす合図か待ちを作れなければ `Limit`
/// - 後: ポートでなければ ERROR_INVALID_HANDLE の [`refuse`]。受けられる知らせがあれば [`deliver`]。無ければ、`alertable` が 0 でなく積まれた手続きがあればそれを呼んで [`alerted`] @test(sake::guests apcwait::the_default_host_matches_windows)、0 ミリ秒ならすぐ時間切れの [`refuse`]、他は待たせる @test(sake::guests iocp::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 待ちに加えた後で止まる
/// - 順序: 待つスレッドに加えてから待ち始める
///
/// 篩型で絞らない: ハンドルとミリ秒はゲストの値で、u32 の全ての値をとる
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, u32, Want, (u32, Bool32)) -> Result<Reply, End>)]
fn receive(ctx: &mut Ctx<'_, '_, Kernel32>, handle: u32, want: Want, (millis, alertable): (u32, Bool32)) -> Result<Reply, End> {
    let Some(port) = port_of(ctx, handle) else { return refuse(ctx, want, Refusal::NoPort) };
    let (process, thread) = (ctx.process(), ctx.thread());
    let (dll, _, env) = ctx.parts();
    let before = dll.ports.workers.get(&thread).map(|worker| worker.port);
    let (packet, woken) = dll.ports.ask(thread, port);
    wake(dll, process, env, &woken)?;
    if let Some(before) = before {
        show(dll, process, env, before)?;
    }
    if let Some(packet) = packet {
        return deliver(ctx, port, want, packet);
    }
    let alert = match listen(ctx, alertable, Delivered::Received(want)) {
        Ok(alert) => alert,
        Err(reply) => {
            ctx.dll_mut().ports.runs(thread);
            return Ok(reply);
        }
    };
    if millis == 0 {
        ctx.dll_mut().ports.runs(thread);
        return refuse(ctx, want, Refusal::TimedOut);
    }
    let deadline = deadline_after(&ctx.core().periods, ctx.now(), millis);
    let signal = park::signal_of(ctx, thread)?;
    if let Some(port) = ctx.dll_mut().ports.ports.get_mut(&port) {
        port.waiters.push(thread);
    }
    match or_limit(ctx.env().kernel.wait(thread, &[signal], WaitMode::Any, deadline, alert.interruptible()))? {
        Ok(WaitStart::Blocked) => Ok(Reply::Block(Pending::Port { port, want })),
        Ok(WaitStart::Done(outcome)) => woken_by(ctx, thread, port, want, outcome),
        Err(resource) => Err(End::Limit(resource)),
    }
}
