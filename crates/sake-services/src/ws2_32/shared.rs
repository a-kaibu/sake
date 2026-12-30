//! 接続・送受信・select の関数が、[`sake_net_core::sockets`] を呼ぶための文脈の読み方。

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::unsupported;
use sake::win::args::{DataLength, SocketHandle};
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::handles::{Handle, NetOwner, SocketKey};
use sake::win::state;
use sake::win::step::{Guest, Halt, concluded};
use sake_net_core::inet::{Endpoint, Transport};
use sake_net_core::socket::{Family, Held};
use sake_net_core::sockets::{self, Opened};
use sake_net_core::winsock::Denied;

use crate::ws2_32::Ws2_32;
use crate::ws2_32::sockets::winsock;

/// 計算の止まる訳を、関数 `api` の終わりにする。メモリの失敗は、計算の側で扱わない使い方にしてある。
fn halted<T>(api: &'static str, outcome: Result<T, Halt>) -> Result<T, End> {
    outcome.map_err(|halt| match halt {
        Halt::Refused(case) => unsupported(api, case),
        Halt::Exhausted(resource) => End::Limit(resource),
        Halt::Broken(broken) => End::Broken(broken),
        Halt::Fault(_) => state("ソケットの関数の、扱わない使い方にしていないメモリの失敗"),
    })
}

/// 呼んだプロセスのメモリ。
fn guest<'a>(ctx: &'a mut Ctx<'_, '_, Ws2_32>) -> Guest<'a> {
    let process = ctx.process();
    Guest::new(ctx.env(), process)
}

/// ソケットの関数 `api` の引数 `socket` のソケット。
pub(super) fn find(ctx: &mut Ctx<'_, '_, Ws2_32>, api: &'static str, socket: u32) -> Result<Result<SocketKey, WinError>, End> {
    halted(api, winsock(ctx).find(socket))
}

/// ソケットの関数 `api` の引数 `socket` のソケットと、その種類と家族。
pub(super) fn opened(ctx: &mut Ctx<'_, '_, Ws2_32>, api: &'static str, socket: SocketHandle) -> Result<Result<Opened, WinError>, End> {
    halted(api, winsock(ctx).opened(socket.0))
}

/// ハンドルの表で番号 `handle` が指す物。
pub(super) fn held(ctx: &mut Ctx<'_, '_, Ws2_32>, handle: Handle) -> Held<SocketKey> {
    winsock(ctx).held(handle)
}

/// ソケット `key` の運び方と家族。
pub(super) fn traits(ctx: &mut Ctx<'_, '_, Ws2_32>, key: SocketKey) -> Result<(Transport, Family), End> {
    halted("ws2_32", winsock(ctx).traits(key))
}

/// 呼び出したプロセスのソケット `key` の、通信の表での名前。
pub(super) const fn owner(ctx: &Ctx<'_, '_, Ws2_32>, key: SocketKey) -> NetOwner {
    NetOwner::Guest(ctx.core().process, key)
}

/// 表の答え `answer` の返事。
pub(super) fn answered(ctx: &mut Ctx<'_, '_, Ws2_32>, answer: Result<(), Denied>) -> Result<Reply, End> {
    concluded(ctx, "ws2_32", Ok(sockets::answered(answer)))
}

/// AF_INET の宛先 `(address, length)`。
pub(super) fn destination(ctx: &mut Ctx<'_, '_, Ws2_32>, api: &'static str, (address, length): (Va, DataLength)) -> Result<Result<Endpoint, WinError>, End> {
    halted(api, sockets::destination(&mut guest(ctx), (address, length.0)))
}

/// 長さの入れ物 `length` の値が sockaddr_in の 16 に足りないか。
pub(super) fn too_short(ctx: &mut Ctx<'_, '_, Ws2_32>, api: &'static str, length: Va) -> Result<bool, End> {
    halted(api, sockets::too_short(&mut guest(ctx), length))
}

/// `out` へ sockaddr_in の `name` を、`length` へ 16 を書く。
pub(super) fn put_name(ctx: &mut Ctx<'_, '_, Ws2_32>, api: &'static str, name_at: (Va, Va), name: Endpoint) -> Result<(), End> {
    halted(api, sockets::put_name(&mut guest(ctx), name_at, name))
}

/// 番地と長さの入れ物へ `name` を書いて答える。
pub(super) fn write_name(ctx: &mut Ctx<'_, '_, Ws2_32>, api: &'static str, name_at: (Va, Va), name: Endpoint) -> Result<Reply, End> {
    let answer = halted(api, sockets::write_name(&mut guest(ctx), name_at, name))?;
    concluded(ctx, api, Ok(answer))
}
