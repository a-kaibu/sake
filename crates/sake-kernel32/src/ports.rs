//! 完了ポート (kernel32 の `CreateIoCompletionPort`・`GetQueuedCompletionStatus`・`GetQueuedCompletionStatusEx`・
//! `PostQueuedCompletionStatus`)。
//!
//! ポートは知らせの列と、待つスレッドの積み重ね (後から待ったものを先に起こす) と、知らせを受けて動いているスレッドの数を持つ。
//! 動いている数が作った時の上限に届いている間は知らせを渡さず、受けたスレッドが別のことを待つと次のスレッドへ渡す (Windows 実機:
//! guest/iocp.golden の woken・limit)。起こすのには、番地ごとの列 ([`super::park`]) と同じスレッドごとの合図を使う。

#[cfg(kani)]
mod proofs;

use kome::{ThreadId, WaitOutcome, SignalMode, SignalSpec, WaitMode, WaitStart};
use sake::end::{End, or_limit};
use sake::guest::{host_len, Va};
use sake::win::api::{FALSE, TRUE, Api, api};
use sake::win::ctx::Ctx;
use sake::win::error::{WinError, INVALID_HANDLE_VALUE};
use sake::win::kernel32::{Kernel32, overlapped};
use sake::win::{Reply, state, Pending};
use sake::win::kernel32::ports::{Handed, Packet, PortKey, Want, post_in, show, wake, Binding};
use sake::win::args::{Bool32, DataLength, Millis, Number};
use sake::win::handles::{Handle, Object};
use sake::win::kernel32::apc::Delivered;
use crate::apc::listen;
use sake::win::kernel32::affinity::PROCESSORS;
use sake::win::kernel32::overlapped::Status;
use crate::overlapped::Unbound;
use sake::win::kernel32::pipe::EndKey;
use sake::svc::files::FileKey;
use sake::win::kernel32::wait::deadline_after;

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
/// - 後: 0 ならゲストに見せる CPU の数、他はそのまま @kani(port_limits) @test(sake::guests iocp::the_default_host_matches_windows)
const fn limit_of(threads: u32) -> u32 {
    if threads == 0 { PROCESSORS.count_ones() } else { threads }
}

/// ハンドル `handle` の指すポート。
///
/// # 契約
/// - 拒む: ポートでないものと無いハンドルは `None`
/// - 後: ポートの鍵 @test(sake::guests iocp::the_default_host_matches_windows)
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
/// - 失敗: 変えうる ctx — ポートを作った後でハンドルが尽きて止まる
/// - 順序: ファイルを確かめてからポートを確かめる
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
/// - 失敗: 変えうる ctx — ハンドルが尽きれば、作ったポートが残ったまま止まる (止まった実行は再開しない)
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
/// - 失敗: 変えうる ctx — 積んだ後で起こせずに止まる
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
/// - 失敗: 変えうる ctx — [`receive`] の失敗
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Handle, Va, Va, Va, Millis)) -> Result<Reply, End>)]
fn get_queued_completion_status(ctx: &mut Ctx<'_, '_, Kernel32>, (port, count, key, overlapped, millis): (Handle, Va, Va, Va, Millis)) -> Result<Reply, End> {
    receive(ctx, port.0, Want::One { count, key, overlapped }, (millis.0, Bool32(FALSE)))
}

/// `GetQueuedCompletionStatusEx(ポート, 並び, 長さ, 受けた数, ミリ秒, 警告可能)`。
///
/// # 契約
/// - 拒む: [`receive`] の拒むもの
/// - 後: 長さ 0 は ERROR_INVALID_PARAMETER で FALSE (受けた数は書かない)。他は [`receive`] の答え @test(sake::guests iocp::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — [`receive`] の失敗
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
/// - 失敗: 変えうる ctx — 待ちに加えた後で止まる
/// - 順序: 待つスレッドに加えてから待ち始める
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
    let signal = crate::park::signal_of(ctx, thread)?;
    if let Some(port) = ctx.dll_mut().ports.ports.get_mut(&port) {
        port.waiters.push(thread);
    }
    match or_limit(ctx.env().kernel.wait(thread, &[signal], WaitMode::Any, deadline, alert.interruptible()))? {
        Ok(WaitStart::Blocked) => Ok(Reply::Block(Pending::Port { port, want })),
        Ok(WaitStart::Done(outcome)) => woken_by(ctx, thread, port, want, outcome),
        Err(resource) => Err(End::Limit(resource)),
    }
}

/// ポート `port` に知らせ `packet` を積む。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: 閉じたポートなら何もしない。他は列の終わりに積み、渡せれば待つスレッドを起こす @test(sake::guests iocp::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 積んだ後で起こせずに止まる
pub fn post(ctx: &mut Ctx<'_, '_, Kernel32>, port: PortKey, packet: Packet) -> Result<(), End> {
    let process = ctx.process();
    let (dll, _, env) = ctx.parts();
    post_in(dll, process, env, port, packet)
}

/// ゲストがポート `port` のハンドルを閉じた。
///
/// # 契約
/// - 拒む: 無いポートなら内部の不変条件の違反。kome の失敗なら `End`
/// - 後: ポートを消し、待つスレッドを ERROR_ABANDONED_WAIT_0 で起こす @test(sake::guests iocp::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 消した後で起こせずに止まる
pub(super) fn close(ctx: &mut Ctx<'_, '_, Kernel32>, port: PortKey) -> Result<(), End> {
    let process = ctx.process();
    let (dll, _, env) = ctx.parts();
    let woken = dll.ports.remove(port).ok_or(state("閉じる完了ポートが無い"))?;
    wake(dll, process, env, &woken)?;
    env.kernel.release_object(process, port.ready)?;
    Ok(())
}

/// 知らせの待ちが解けた。
///
/// # 契約
/// - 拒む: 合図か時間切れの他で解けたか、時間切れのスレッドがポートで待っていないか、起こされたのに渡されたものが無ければ内部の不変条件の違反
/// - 後: 渡された知らせなら [`deliver`]。ポートが閉じたか時間切れなら [`refuse`] (時間切れのスレッドは待つものから外れ、ポートに付いて動く) @test(sake::guests iocp::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 待つものから外した後で止まる
pub fn woken_by(ctx: &mut Ctx<'_, '_, Kernel32>, thread: ThreadId, port: PortKey, want: Want, outcome: WaitOutcome) -> Result<Reply, End> {
    match outcome {
        WaitOutcome::Signaled { .. } => match ctx.dll_mut().ports.handed.remove(&thread) {
            Some(Handed::Packet(packet)) => deliver(ctx, port, want, packet),
            Some(Handed::Abandoned) => refuse(ctx, want, Refusal::Abandoned),
            None => Err(state("起こされたスレッドに渡された知らせが無い")),
        },
        WaitOutcome::TimedOut => {
            let ports = &mut ctx.dll_mut().ports;
            if !ports.leave(thread, port) {
                return Err(state("時間切れのスレッドがポートで待っていない"));
            }
            refuse(ctx, want, Refusal::TimedOut)
        }
        WaitOutcome::AllSignaled | WaitOutcome::Interrupted => Err(state("知らせの待ちが合図と時間切れの他で解けた")),
    }
}

/// 知らせを受けられなかった理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// ポートのハンドルでない。
    NoPort,
    /// 時間切れ。
    TimedOut,
    /// 待つ間にポートが閉じた。
    Abandoned,
    /// 積まれた手続きを呼んで解けた。
    Alerted,
}

/// 積まれた手続きを呼び終えた、知らせを受ける関数の答え。
///
/// # 契約
/// - 拒む: [`refuse`] の拒むもの
/// - 後: [`Refusal::Alerted`] の [`refuse`] @test(sake::guests apcwait::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — [`refuse`] の失敗
pub(crate) fn alerted(ctx: &mut Ctx<'_, '_, Kernel32>, want: Want) -> Result<Reply, End> {
    refuse(ctx, want, Refusal::Alerted)
}

/// 知らせを受けられなかった答え。
///
/// # 契約
/// - 拒む: 最後のエラーを書けなければ `End`
/// - 後: 一つを受ける関数は OVERLAPPED の番地に NULL を (閉じたポートなら値にも 0 を) 書き、まとめて受ける関数は受けた数に 0 を (ポートでないハンドルなら書かずに)、ERROR_INVALID_HANDLE・WAIT_TIMEOUT・ERROR_ABANDONED_WAIT_0 で FALSE。書けなければ access violation @test(sake::guests iocp::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 書いた後で止まる
pub fn refuse(ctx: &mut Ctx<'_, '_, Kernel32>, want: Want, refusal: Refusal) -> Result<Reply, End> {
    let zero = 0u32.to_le_bytes();
    let (error, cleared) = match (refusal, want) {
        (Refusal::NoPort, Want::One { overlapped, .. }) => (WinError::INVALID_HANDLE, [Some(overlapped), None]),
        (Refusal::NoPort, Want::Many { .. }) => (WinError::INVALID_HANDLE, [None, None]),
        (Refusal::TimedOut, Want::One { overlapped, .. }) => (WinError::TIMED_OUT, [Some(overlapped), None]),
        (Refusal::TimedOut, Want::Many { removed, .. }) => (WinError::TIMED_OUT, [Some(removed), None]),
        (Refusal::Alerted, Want::One { overlapped, .. }) => (WinError::IO_COMPLETION, [Some(overlapped), None]),
        (Refusal::Alerted, Want::Many { removed, .. }) => (WinError::IO_COMPLETION, [Some(removed), None]),
        (Refusal::Abandoned, Want::One { overlapped, key, .. }) => (WinError::ABANDONED_WAIT, [Some(overlapped), Some(key)]),
        (Refusal::Abandoned, Want::Many { removed, .. }) => (WinError::ABANDONED_WAIT, [Some(removed), None]),
    };
    for at in cleared.into_iter().flatten() {
        if let Err(reply) = ctx.write_or_raise(at, &zero)? {
            return Ok(reply);
        }
    }
    ctx.fail(error, FALSE)
}

/// 受けた知らせ `packet` を書いて答える。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: 一つを受ける関数は転送量・値・OVERLAPPED の番地を書き、済んだ知らせなら最後のエラーを変えずに TRUE、失敗の知らせならその最後のエラーで FALSE。まとめて受ける関数は `packet` に続けて残りの知らせを長さまで取り、値・番地・結果の番号・転送量の組を並べて数を書き TRUE。書けなければ access violation @test(sake::guests iocp::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 列から取った後で止まる
pub fn deliver(ctx: &mut Ctx<'_, '_, Kernel32>, port: PortKey, want: Want, packet: Packet) -> Result<Reply, End> {
    let process = ctx.process();
    let failure = match want {
        Want::One { count, key, overlapped } => {
            for (at, value) in [(count, packet.count), (key, packet.key), (overlapped, packet.overlapped)] {
                if let Err(reply) = ctx.write_or_raise(at, &value.to_le_bytes())? {
                    return Ok(reply);
                }
            }
            overlapped::last_error(packet.status)
        }
        Want::Many { entries, room, removed } => {
            let mut taken = vec![packet];
            let more = host_len(room.saturating_sub(1));
            if let Some(port) = ctx.dll_mut().ports.ports.get_mut(&port) {
                taken.extend(port.packets.drain(..more.min(port.packets.len())));
            }
            let bytes: Vec<u8> = taken.iter().flat_map(|packet| [packet.key, packet.overlapped, packet.status.code(), packet.count]).flat_map(u32::to_le_bytes).collect();
            let number = u32::try_from(taken.len()).map_err(|_| state("受けた知らせの数"))?;
            for (at, bytes) in [(entries, bytes.as_slice()), (removed, number.to_le_bytes().as_slice())] {
                if let Err(reply) = ctx.write_or_raise(at, bytes)? {
                    return Ok(reply);
                }
            }
            None
        }
    };
    let (dll, _, env) = ctx.parts();
    show(dll, process, env, port)?;
    match failure {
        Some(error) => ctx.fail(error, FALSE),
        None => Ok(Reply::Return(TRUE)),
    }
}
