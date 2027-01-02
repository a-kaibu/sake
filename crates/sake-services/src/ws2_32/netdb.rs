//! 名前の表の関数の行と、状態を借りる所。処理は [`sake_net_core::netdb::calls`]。

use sake::win::api::{Api, api};
use sake::win::ctx::Ctx;
use sake_net_core::netdb::calls::host::{GetHostByAddr, GetHostByName};
use sake_net_core::netdb::calls::{Databases, GetProtoByName, GetProtoByNumber, GetServByName, GetServByPort};

use crate::ws2_32::Ws2_32;

/// 名前と番地、port とプロトコルを引く関数。
pub static APIS: [Api; 6] = [
    api!(Ws2_32, "gethostbyaddr", step(databases) GetHostByAddr, loads Unmeasured),
    api!(Ws2_32, "gethostbyname", step(databases) GetHostByName, loads Unmeasured),
    api!(Ws2_32, "getprotobyname", step(databases) GetProtoByName, loads Unmeasured),
    api!(Ws2_32, "getprotobynumber", step(databases) GetProtoByNumber, loads Unmeasured),
    api!(Ws2_32, "getservbyname", step(databases) GetServByName, loads Unmeasured),
    api!(Ws2_32, "getservbyport", step(databases) GetServByPort, loads Unmeasured),
];

/// 名前の表の関数が借りる状態。
fn databases<'a>(ctx: &'a mut Ctx<'_, '_, Ws2_32>) -> Databases<'a> {
    let (process, thread, width) = (ctx.process(), ctx.thread(), ctx.view().word());
    let (ws2, net, env) = ctx.neighbours();
    let guest = sake_winapi::guest::Guest::new(env, process);
    let host = &sake_kernel32::COMPUTER_NAME;
    Databases { started: ws2.started, machine: &mut net.machine, blocks: &mut ws2.blocks, looking: &mut ws2.looking, thread, host, width, guest }
}
