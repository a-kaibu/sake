//! `getaddrinfo` の表の行と、状態を借りる所、頼みの運び方。処理は [`sake_net_core::sockets::name`]。

use core::fmt::Debug;

use sake::end::End;
use sake::win::api::{Api, api};
use sake::win::ctx::Ctx;
use sake::win::step::{Arrived, Carried, Carry, Keep};
use sake_net_core::sockets::name::{GetAddrInfo, Named, NameAsk, Naming};
use sake_save::Save;
use sake_winapi::alloc::Allocate;

use crate::sakenet::{park, rung};
use crate::ws2_32::{Ws2_32, only_32_bit, waits};

/// 名前から住所を引く関数。
pub static APIS: [Api; 1] = [
    only_32_bit(api!(Ws2_32, "getaddrinfo", step(naming) GetAddrInfo, loads Unmeasured)),
];

/// `getaddrinfo` が借りる状態。
fn naming<'a>(ctx: &'a mut Ctx<'_, '_, Ws2_32>) -> Naming<'a> {
    let (process, thread) = (ctx.process(), ctx.thread());
    let (ws2, net, env) = ctx.neighbours();
    let guest = sake_winapi::guest::Guest::new(env, process);
    Naming { started: ws2.started, machine: &mut net.machine, guest, looking: &mut ws2.looking, thread, host: &sake_kernel32::COMPUTER_NAME }
}

impl Carry<Ws2_32> for NameAsk {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, Ws2_32>, keep: Keep<N>) -> Result<Carried<Named, N>, End> {
        match self {
            Self::Wait => {
                let bell = waits::bell(ctx)?;
                Ok(match park(ctx, (bell, None), keep)? {
                    Carried::Now((), keep) => Carried::Now(Named::Woken, keep),
                    Carried::Later(reply) => Carried::Later(reply),
                })
            }
            Self::Allocate(sizes) => Ok(match Allocate(sizes).carry(ctx, keep)? {
                Carried::Now(blocks, keep) => Carried::Now(Named::Blocks(blocks), keep),
                Carried::Later(reply) => Carried::Later(reply),
            }),
        }
    }

    fn received(arrived: Arrived<'_>) -> Result<Named, End> {
        rung(arrived)?;
        Ok(Named::Woken)
    }
}
