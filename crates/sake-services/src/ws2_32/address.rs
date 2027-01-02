//! ws2_32 の住所と番号の関数の表と、状態を借りる所。処理は [`sake_net_core::address::calls`]。

use kome::ThreadId;
use sake::end::End;
use sake::win::api::{Api, api};
use sake::win::ctx::{Ctx, DllState as _};
use sake::win::leaf::Loans;
use sake::win::step::Guest;
use sake::win::{Env, Windows, state};
use sake_net_core::address::calls::{Naming, Ntoa, SetLastError, inet_addr, swap_long, swap_short};
use sake_net_core::address::calls::presentation::{inet_ntop, inet_ntop_w, inet_pton, inet_pton_w};

use crate::ws2_32::{Ws2_32, guest, unit};

/// この DLL の住所と番号の関数。
pub static APIS: [Api; 11] = [
    api!(Ws2_32, "InetNtopW", pure(guest) inet_ntop_w),
    api!(Ws2_32, "InetPtonW", pure(guest) inet_pton_w),
    api!(Ws2_32, "WSASetLastError", step(unit) SetLastError),
    api!(Ws2_32, "htonl", pure(unit) swap_long),
    api!(Ws2_32, "htons", pure(unit) swap_short),
    api!(Ws2_32, "inet_addr", pure(guest) inet_addr),
    api!(Ws2_32, "inet_ntoa", step(naming) Ntoa),
    api!(Ws2_32, "inet_ntop", pure(guest) inet_ntop),
    api!(Ws2_32, "inet_pton", pure(guest) inet_pton),
    api!(Ws2_32, "ntohl", pure(unit) swap_long),
    api!(Ws2_32, "ntohs", pure(unit) swap_short),
];

/// inet_ntoa が借りる状態。
fn naming<'a>(ctx: &'a mut Ctx<'_, '_, Ws2_32>) -> Naming<'a> {
    let (process, thread) = (ctx.process(), ctx.thread());
    let (ws2, _, env) = ctx.parts();
    Naming { texts: &mut ws2.texts, thread, guest: Guest::new(env, process) }
}


/// 終わったスレッド `thread` の inet_ntoa と名前の表の答えの入れ物をプロセスのヒープへ返す。前にゲストが解放していれば、ヒープは変わらない。
///
/// # Errors
///
/// ws2_32 の状態を渡されていない。
pub(super) fn thread_ended(loans: &mut Loans<'_>, (win, env): (&mut Windows, &mut Env<'_>), thread: ThreadId) -> Result<(), End> {
    let process = win.process();
    let (ws2, net, _) = Ws2_32::lend(loans, process).ok_or(state("ws2_32 の状態"))?;
    net.blocked.remove(&(process, thread));
    if let Some(lookup) = ws2.looking.remove(&thread) {
        net.machine.forget_lookup(lookup);
    }
    if let Some(bell) = ws2.bell_left(thread) {
        env.kernel.release_object(process, bell)?;
    }
    for place in ws2.texts.left(thread).into_iter().chain(ws2.blocks.left(thread)) {
        win.free_process_block(place);
    }
    Ok(())
}
