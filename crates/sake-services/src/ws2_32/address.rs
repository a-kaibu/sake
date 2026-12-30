//! ws2_32 の住所と番号の関数の表と、状態を借りる所。処理は [`sake_net_core::address::calls`]。

use kome::ThreadId;
use sake::end::End;
use sake::win::api::{Api, Widths, api};
use sake::win::ctx::{Ctx, DllState as _};
use sake::win::leaf::Loans;
use sake::win::step::Guest;
use sake::win::{Env, Windows, state};
use sake_net_core::address::calls::{Naming, Ntoa, SetLastError, inet_addr, swap_long, swap_short};

use crate::ws2_32::Ws2_32;

/// この DLL の住所と番号の関数。
pub static APIS: [Api; 7] = [
    only_32_bit(api!(Ws2_32, "WSASetLastError", step(unit) SetLastError)),
    api!(Ws2_32, "htonl", narrow pure(unit) swap_long),
    api!(Ws2_32, "htons", narrow pure(unit) swap_short),
    api!(Ws2_32, "inet_addr", narrow pure(memory) inet_addr),
    only_32_bit(api!(Ws2_32, "inet_ntoa", step(naming) Ntoa)),
    api!(Ws2_32, "ntohl", narrow pure(unit) swap_long),
    api!(Ws2_32, "ntohs", narrow pure(unit) swap_short),
];

/// 32 ビットのプログラムの呼び出しだけを扱う行。
const fn only_32_bit(api: Api) -> Api {
    Api { widths: Widths::Narrow, ..api }
}

/// 状態を借りない関数のビュー。
const fn unit(_: &mut Ctx<'_, '_, Ws2_32>) {}

/// inet_addr が借りるメモリ。
fn memory<'a>(ctx: &'a mut Ctx<'_, '_, Ws2_32>) -> Guest<'a> {
    let process = ctx.process();
    Guest::new(ctx.env(), process)
}

/// inet_ntoa が借りる状態。
fn naming<'a>(ctx: &'a mut Ctx<'_, '_, Ws2_32>) -> Naming<'a> {
    let (process, thread) = (ctx.process(), ctx.thread());
    let (ws2, _, env) = ctx.parts();
    Naming { texts: &mut ws2.texts, thread, guest: Guest::new(env, process) }
}


/// 終わったスレッド `thread` の inet_ntoa の入れ物をプロセスのヒープへ返す。前にゲストが解放していれば、ヒープは変わらない。
///
/// # Errors
///
/// ws2_32 の状態を渡されていない。
pub(super) fn thread_ended(loans: &mut Loans<'_>, (win, env): (&mut Windows, &mut Env<'_>), thread: ThreadId) -> Result<(), End> {
    let process = win.process();
    let (ws2, net, _) = Ws2_32::lend(loans, process).ok_or(state("ws2_32 の状態"))?;
    net.blocked.remove(&(process, thread));
    if let Some(bell) = ws2.bell_left(thread) {
        env.kernel.release_object(process, bell)?;
    }
    if let Some(place) = ws2.texts.left(thread) {
        win.free_process_block(place);
    }
    Ok(())
}
