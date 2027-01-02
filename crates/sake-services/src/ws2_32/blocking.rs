//! ws2_32 の待つ関数の表と、状態を借りる所、頼みの運び方。処理は [`sake_net_core::sockets`]。

use core::fmt::Debug;

use sake::end::End;
use sake::win::api::{Api, api};
use sake::win::companions::Deed;
use sake::win::ctx::Ctx;
use sake::win::step::{Arrived, Carried, Carry, Keep};
use sake_net_core::sockets::blocking::{Blocking, SocketAsk};
use sake_net_core::sockets::connect::{Accept, Connect};
use sake_net_core::sockets::datagram::{RecvFrom, SendTo};
use sake_net_core::sockets::events::{EnumNetworkEvents, EventSelect};
use sake_net_core::sockets::select::Select;
use sake_net_core::sockets::stream::{Recv, Send};
use sake_net_core::sockets::vectored::{WsaRecv, WsaRecvFrom, WsaSend, WsaSendTo};
use sake_save::Save;

use crate::sakenet::{park, rung};
use crate::ws2_32::sockets::lent;
use crate::ws2_32::{Ws2_32, waits};

/// 待つ関数。
pub static APIS: [Api; 13] = [
    api!(Ws2_32, "WSAEnumNetworkEvents", step(blocking) EnumNetworkEvents),
    api!(Ws2_32, "WSAEventSelect", step(blocking) EventSelect),
    api!(Ws2_32, "WSARecv", step(blocking) WsaRecv),
    api!(Ws2_32, "WSARecvFrom", step(blocking) WsaRecvFrom),
    api!(Ws2_32, "WSASend", step(blocking) WsaSend),
    api!(Ws2_32, "WSASendTo", step(blocking) WsaSendTo),
    api!(Ws2_32, "accept", step(blocking) Accept),
    api!(Ws2_32, "connect", step(blocking) Connect),
    api!(Ws2_32, "recv", step(blocking) Recv),
    api!(Ws2_32, "recvfrom", step(blocking) RecvFrom),
    api!(Ws2_32, "select", step(blocking) Select),
    api!(Ws2_32, "send", step(blocking) Send),
    api!(Ws2_32, "sendto", step(blocking) SendTo),
];

/// 待つ関数が借りる状態。
fn blocking<'a>(ctx: &'a mut Ctx<'_, '_, Ws2_32>) -> Blocking<'a> {
    let now = ctx.env().started().0.nanos();
    let word = ctx.view().word();
    let (winsock, _, guest) = lent(ctx);
    Blocking { winsock, guest, now, word }
}

impl Carry<Ws2_32> for SocketAsk {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, Ws2_32>, keep: Keep<N>) -> Result<Carried<(), N>, End> {
        match self {
            Self::Ring => {
                waits::changed(ctx)?;
                Ok(Carried::Now((), keep))
            }
            Self::Made => {
                ctx.parts().1.deeds.mark(Deed::Socket);
                Ok(Carried::Now((), keep))
            }
            Self::Wait(deadline) => {
                let bell = waits::bell(ctx)?;
                park(ctx, (bell, deadline), keep)
            }
        }
    }

    fn received(arrived: Arrived<'_>) -> Result<(), End> {
        rung(arrived)
    }
}
