//! ws2_32 のその場で答えの出るソケットの関数の表と、状態を借りる所。処理は [`sake_net_core::sockets`]。

use kome::SignalOp;
use sake::win::api::{Api, api};
use sake::win::companions::{Deed, Deeds};
use sake::win::ctx::Ctx;
use sake::win::step::{Guest, Halt};
use sake_net_core::sockets::free::FreeAddrInfo;
use sake_net_core::sockets::halting::shutdown;
use sake_net_core::sockets::listed::is_set;
use sake_net_core::sockets::{Live, Winsock};
use sake_net_core::sockets::bound::{Naming, bind, getpeername, getsockname, listen};
use sake_net_core::sockets::make::{Making, Marks, closesocket, socket};
use sake_net_core::sockets::options::{Options, getsockopt, ioctlsocket, setsockopt};

use crate::ws2_32::{Ws2_32, guest, only_32_bit};

/// その場で答えの出るソケットの関数。
pub static APIS: [Api; 12] = [
    api!(Ws2_32, "__WSAFDIsSet", narrow pure(guest) is_set),
    only_32_bit(api!(Ws2_32, "freeaddrinfo", step(guest) FreeAddrInfo)),
    api!(Ws2_32, "getpeername", narrow pure(naming) getpeername),
    api!(Ws2_32, "shutdown", narrow pure(calling) shutdown::<Calling>),
    api!(Ws2_32, "bind", narrow pure(naming) bind),
    api!(Ws2_32, "closesocket", narrow pure(winsock) closesocket),
    api!(Ws2_32, "getsockname", narrow pure(naming) getsockname),
    api!(Ws2_32, "getsockopt", narrow pure(options) getsockopt),
    api!(Ws2_32, "ioctlsocket", narrow pure(options) ioctlsocket),
    api!(Ws2_32, "listen", narrow pure(winsock) listen),
    api!(Ws2_32, "setsockopt", narrow pure(options) setsockopt),
    api!(Ws2_32, "socket", narrow pure(making) socket::<Made>),
];

/// ソケットの状態と、ゲストのメモリを借りる。
fn lent<'a>(ctx: &'a mut Ctx<'_, '_, Ws2_32>) -> (Winsock<'a>, &'a mut Deeds, Guest<'a>) {
    let process = ctx.process();
    let (ws2, net, core, env) = ctx.surroundings();
    let winsock = Winsock { started: ws2.started, table: &mut ws2.sockets, handles: &mut core.handles, machine: &mut net.machine, process };
    (winsock, &mut core.deeds, Guest::new(env, process))
}

/// ソケットの状態。
pub(super) fn winsock<'a>(ctx: &'a mut Ctx<'_, '_, Ws2_32>) -> Winsock<'a> {
    lent(ctx).0
}

/// bind と getsockname が借りる状態。
fn naming<'a>(ctx: &'a mut Ctx<'_, '_, Ws2_32>) -> Naming<'a> {
    let (winsock, _, guest) = lent(ctx);
    Naming { winsock, guest }
}

/// 設定の関数が借りる状態。
fn options<'a>(ctx: &'a mut Ctx<'_, '_, Ws2_32>) -> Options<'a> {
    let now = ctx.now().nanos();
    let (winsock, _, guest) = lent(ctx);
    Options { winsock, guest, now }
}

/// プログラムがソケットを作った覚えを、動作の覚えに付ける。
struct Made<'a>(&'a mut Deeds);

impl Marks for Made<'_> {
    fn socket_made(&mut self) {
        self.0.mark(Deed::Socket);
    }
}

/// socket が借りる状態。
fn making<'a>(ctx: &'a mut Ctx<'_, '_, Ws2_32>) -> Making<'a, Made<'a>> {
    let (winsock, deeds, _) = lent(ctx);
    Making { winsock, marks: Made(deeds) }
}

/// ソケットの状態を借り直し、止まっているスレッドを起こせる、呼び出しの全て。
struct Calling<'a, 'w, 'e>(&'a mut Ctx<'w, 'e, Ws2_32>);

/// shutdown が借りる状態。
const fn calling<'a, 'w, 'e>(ctx: &'a mut Ctx<'w, 'e, Ws2_32>) -> Calling<'a, 'w, 'e> {
    Calling(ctx)
}

impl Live for Calling<'_, '_, '_> {
    fn winsock(&mut self) -> Winsock<'_> {
        winsock(self.0)
    }

    fn changed(&mut self) -> Result<(), Halt> {
        let ctx = &mut *self.0;
        for bell in ctx.beside().dll().bells() {
            ctx.env().kernel.signal(bell.process, bell.object, SignalOp::Set(1))?;
        }
        Ok(())
    }
}
