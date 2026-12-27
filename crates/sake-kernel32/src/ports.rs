//! 完了ポート (kernel32 の `CreateIoCompletionPort`・`GetQueuedCompletionStatus`・`GetQueuedCompletionStatusEx`・
//! `PostQueuedCompletionStatus`)。
//!
//! ポートは知らせの列と、待つスレッドの積み重ね (後から待ったものを先に起こす) と、知らせを受けて動いているスレッドの数を持つ。
//! 動いている数が作った時の上限に届いている間は知らせを渡さず、受けたスレッドが別のことを待つと次のスレッドへ渡す (Windows 実機:
//! guest/iocp.golden の woken・limit)。起こすのには、番地ごとの列 ([`super::park`]) と同じスレッドごとの合図を使う。

#[cfg(kani)]
mod proofs;

use kome::{SignalMode, SignalSpec};
use sake::end::{End, or_limit};
use sake::svc::files::FileKey;
use sake::win::Reply;
use sake::win::api::{Api, Widths, api};
use sake::win::args::Number;
use sake::win::ctx::Ctx;
use sake::win::error::{INVALID_HANDLE_VALUE, WinError};
use sake::win::handles::{Handle, Object};
use sake::win::kernel32::Kernel32;
use sake::win::kernel32::affinity::PROCESSORS;
use sake::win::kernel32::pipe::EndKey;
use sake::win::kernel32::ports::{Binding, PortKey};
use sake_kernel32_core::ports::calls::{GetQueuedCompletionStatus, GetQueuedCompletionStatusEx, Receiving, post_queued_completion_status};

use crate::overlapped::Unbound;

/// 関数の表。
pub static APIS: [Api; 4] = [
    api!(Kernel32, "CreateIoCompletionPort", create_io_completion_port),
    Api { widths: Widths::Narrow, ..api!(Kernel32, "GetQueuedCompletionStatus", step(receiving) GetQueuedCompletionStatus) },
    Api { widths: Widths::Narrow, ..api!(Kernel32, "GetQueuedCompletionStatusEx", step(receiving) GetQueuedCompletionStatusEx) },
    Api { widths: Widths::Narrow, ..api!(Kernel32, "PostQueuedCompletionStatus", pure(receiving) post_queued_completion_status) },
];

/// 受ける関数の触る所は呼び出しの文脈。
fn receiving<'a>(ctx: &'a mut Ctx<'_, '_, Kernel32>) -> &'a mut dyn Receiving {
    ctx
}

/// 作る時に渡した上限 `threads` の、同時に動かす数。
///
/// # 契約
/// - 後: 0 ならゲストに見せる CPU の数、他はそのまま @kani(port_limits) @test(sake::guests iocp::the_default_host_matches_windows)
const fn limit_of(threads: u32) -> u32 {
    if threads == 0 { PROCESSORS.count_ones() } else { threads }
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
        let Some(known) = ctx.port_of(port) else { return ctx.fail(WinError::INVALID_HANDLE, 0) };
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
