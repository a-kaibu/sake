//! ws2_32 の待つ関数の表と、状態を借りる所、頼みの運び方。処理は [`sake_net_core::sockets`]。

use core::fmt::Debug;

use kome::{Deadline, Instant, WaitMode};
use sake::end::End;
use sake::win::api::{Api, api};
use sake::win::companions::Deed;
use sake::win::ctx::Ctx;
use sake::win::state;
use sake::win::step::{Arrived, Carried, Carry, Keep};
use sake_net_core::sockets::blocking::{Blocking, SocketAsk};
use sake_net_core::sockets::connect::{Accept, Connect};
use sake_net_core::sockets::datagram::{RecvFrom, SendTo};
use sake_net_core::sockets::select::Select;
use sake_net_core::sockets::stream::{Recv, Send};
use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;
use sake_winapi::wait::{Signals, Wait, Woken};

use crate::ws2_32::sockets::lent;
use crate::ws2_32::{Ws2_32, only_32_bit, waits};

/// 待つ関数。
pub static APIS: [Api; 7] = [
    only_32_bit(api!(Ws2_32, "accept", step(blocking) Accept)),
    only_32_bit(api!(Ws2_32, "connect", step(blocking) Connect)),
    only_32_bit(api!(Ws2_32, "recv", step(blocking) Recv)),
    only_32_bit(api!(Ws2_32, "recvfrom", step(blocking) RecvFrom)),
    only_32_bit(api!(Ws2_32, "select", step(blocking) Select)),
    only_32_bit(api!(Ws2_32, "send", step(blocking) Send)),
    only_32_bit(api!(Ws2_32, "sendto", step(blocking) SendTo)),
];

/// 待つ関数が借りる状態。
fn blocking<'a>(ctx: &'a mut Ctx<'_, '_, Ws2_32>) -> Blocking<'a> {
    let now = ctx.now().nanos();
    let (winsock, _, guest) = lent(ctx);
    Blocking { winsock, guest, now }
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
                let thread = ctx.thread();
                let process = ctx.process();
                let bell = waits::bell(ctx)?;
                ctx.beside().dll_mut().blocked.insert((process, thread), bell);
                let deadline = deadline.map(|at| Deadline::At(Instant::from_nanos(at))).absent(Absent::Unset, Deadline::Never);
                let wait = Wait { signals: Signals::One(bell), mode: WaitMode::Any, deadline, alertable: false };
                Ok(match wait.carry(ctx, keep)? {
                    Carried::Now(_, keep) => Carried::Now((), keep),
                    Carried::Later(reply) => Carried::Later(reply),
                })
            }
        }
    }

    fn received(arrived: Arrived<'_>) -> Result<(), End> {
        match arrived {
            Arrived::Woken(Woken::Signaled(_) | Woken::TimedOut) => Ok(()),
            Arrived::Returned(..) | Arrived::Woken(_) => Err(state("鈴を待つ続きに、別の知らせが届いた")),
        }
    }
}
