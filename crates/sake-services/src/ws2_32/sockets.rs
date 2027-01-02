//! ws2_32 のその場で答えの出るソケットの関数の表と、状態を借りる所。処理は [`sake_net_core::sockets`]。

use sake::win::api::{Api, api};
use sake::win::companions::{Deed, Deeds};
use sake::win::ctx::Ctx;
use sake_winapi::word::Word;
use sake::win::step::{Guest, Halt};
use sake_net_core::sockets::free::FreeAddrInfo;
use sake_net_core::sockets::halting::shutdown;
use sake_net_core::sockets::listed::is_set;
use sake_net_core::sockets::{Live, Winsock};
use sake_net_core::sockets::bound::{Naming, bind, getpeername, getsockname, listen};
use sake_net_core::sockets::make::{Making, Marks, closesocket, socket, wsa_socket};
use sake_net_core::sockets::ioctl::wsa_ioctl;
use sake_net_core::sockets::options::{Options, getsockopt, ioctlsocket, setsockopt};

use crate::ws2_32::{Calling, Ringing as _, Ws2_32, calling, guest};

/// その場で答えの出るソケットの関数。
pub static APIS: [Api; 15] = [
    api!(Ws2_32, "__WSAFDIsSet", pure(guest) is_set),
    api!(Ws2_32, "freeaddrinfo", step(guest) FreeAddrInfo),
    api!(Ws2_32, "getpeername", pure(naming) getpeername),
    api!(Ws2_32, "shutdown", pure(calling) shutdown::<Calling>),
    api!(Ws2_32, "bind", pure(naming) bind),
    api!(Ws2_32, "closesocket", pure(winsock) closesocket),
    api!(Ws2_32, "getsockname", pure(naming) getsockname),
    api!(Ws2_32, "getsockopt", pure(options) getsockopt),
    api!(Ws2_32, "ioctlsocket", pure(options) ioctlsocket),
    api!(Ws2_32, "WSAIoctl", pure(ioctl) wsa_ioctl),
    api!(Ws2_32, "listen", pure(winsock) listen),
    api!(Ws2_32, "setsockopt", pure(options) setsockopt),
    api!(Ws2_32, "socket", pure(making) socket::<Made>),
    api!(Ws2_32, "WSASocketA", pure(making) wsa_socket::<Made>),
    api!(Ws2_32, "WSASocketW", pure(making) wsa_socket::<Made>),
];

/// ソケットの状態と、ゲストのメモリを借りる。
pub(super) fn lent<'a>(ctx: &'a mut Ctx<'_, '_, Ws2_32>) -> (Winsock<'a>, &'a mut Deeds, Guest<'a>) {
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
    let now = ctx.env().started().0.nanos();
    let (winsock, _, guest) = lent(ctx);
    Options { winsock, guest, now }
}

/// `WSAIoctl` の借りる状態と、呼んだプロセスのポインタの幅。
fn ioctl<'a>(ctx: &'a mut Ctx<'_, '_, Ws2_32>) -> (Options<'a>, Word) {
    let width = ctx.view().word();
    (options(ctx), width)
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
    let (winsock, deeds, guest) = lent(ctx);
    Making { winsock, marks: Made(deeds), guest }
}

impl Live for Calling<'_, '_, '_> {
    fn winsock(&mut self) -> Winsock<'_> {
        winsock(self.0)
    }

    fn changed(&mut self) -> Result<(), Halt> {
        crate::ws2_32::notices::settle(self.0)?;
        let bells = self.0.beside().dll_mut().bells();
        self.ring(bells)
    }
}
