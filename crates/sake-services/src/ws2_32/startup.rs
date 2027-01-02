//! ws2_32 の始まりと終わりの関数の表と、状態を借りる所。処理は [`sake_net_core::startup::calls`]。

use sake::win::api::{Api, api};
use sake::win::ctx::Ctx;
use sake::win::step::{Guest, Halt};
use sake_net_core::startup::calls::{GetLastError, Session, Starting, wsa_cleanup, wsa_startup};
use sake_net_core::startup::hostname::{Asking, get_host_name_w, gethostname};

use crate::ws2_32::{Calling, Ringing as _, Ws2_32, calling, unit};

/// 始まりと終わりの関数。
pub static APIS: [Api; 5] = [
    api!(Ws2_32, "GetHostNameW", pure(asking) get_host_name_w),
    api!(Ws2_32, "gethostname", pure(asking) gethostname),
    api!(Ws2_32, "WSAStartup", pure(starting) wsa_startup),
    api!(Ws2_32, "WSACleanup", pure(calling) wsa_cleanup::<Calling>),
    api!(Ws2_32, "WSAGetLastError", step(unit) GetLastError),
];

/// WSAStartup が借りる状態。
fn starting<'a>(ctx: &'a mut Ctx<'_, '_, Ws2_32>) -> Starting<'a> {
    let process = ctx.process();
    let (ws2, _, env) = ctx.parts();
    Starting { started: &mut ws2.started, guest: Guest::new(env, process) }
}

/// 名前を尋ねる関数が借りる状態。
fn asking<'a>(ctx: &'a mut Ctx<'_, '_, Ws2_32>) -> Asking<'a> {
    let process = ctx.process();
    let (ws2, _, env) = ctx.parts();
    Asking { started: ws2.started, host: &sake_kernel32::COMPUTER_NAME, guest: Guest::new(env, process) }
}

impl Session for Calling<'_, '_, '_> {
    fn started(&mut self) -> &mut u32 {
        &mut self.0.dll_mut().started
    }

    fn close_all(&mut self) -> Result<(), Halt> {
        self.0.dll_mut().sockets.forget();
        let process = self.0.process();
        let bells = self.0.beside().dll_mut().cleaned(process);
        self.ring(bells)
    }
}
