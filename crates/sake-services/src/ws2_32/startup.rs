//! ws2_32 の始まりと終わりの関数の表と、状態を借りる所。処理は [`sake_net_core::startup::calls`]。

use kome::SignalOp;
use sake::win::api::{Api, api};
use sake::win::ctx::Ctx;
use sake::win::step::{Guest, Halt};
use sake_net_core::startup::calls::{GetLastError, Session, Starting, wsa_cleanup, wsa_startup};

use crate::ws2_32::{Ws2_32, only_32_bit, unit};

/// 始まりと終わりの関数。
pub static APIS: [Api; 3] = [
    api!(Ws2_32, "WSAStartup", narrow pure(starting) wsa_startup),
    api!(Ws2_32, "WSACleanup", narrow pure(ending) wsa_cleanup::<Calling>),
    only_32_bit(api!(Ws2_32, "WSAGetLastError", step(unit) GetLastError)),
];

/// WSAStartup が借りる状態。
fn starting<'a>(ctx: &'a mut Ctx<'_, '_, Ws2_32>) -> Starting<'a> {
    let process = ctx.process();
    let (ws2, _, env) = ctx.parts();
    Starting { started: &mut ws2.started, guest: Guest::new(env, process) }
}

/// WSACleanup が借りる、呼び出しの全て。
struct Calling<'a, 'w, 'e>(&'a mut Ctx<'w, 'e, Ws2_32>);

/// WSACleanup が借りる状態。
const fn ending<'a, 'w, 'e>(ctx: &'a mut Ctx<'w, 'e, Ws2_32>) -> Calling<'a, 'w, 'e> {
    Calling(ctx)
}

impl Session for Calling<'_, '_, '_> {
    fn started(&mut self) -> &mut u32 {
        &mut self.0.dll_mut().started
    }

    fn close_all(&mut self) -> Result<(), Halt> {
        let ctx = &mut *self.0;
        ctx.dll_mut().sockets.forget();
        let process = ctx.process();
        for bell in ctx.beside().dll_mut().cleaned(process) {
            ctx.env().kernel.signal(bell.process, bell.object, SignalOp::Set(1))?;
        }
        Ok(())
    }
}
