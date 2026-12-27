//! wininet の関数の表と、状態を借りるビュー。処理は `sake-wininet-core`。

use sake::win::api::{Api, Widths, api};
use sake::win::ctx::Ctx;
use sake::win::step::Guest;
use sake_save::Save;
use sake_wininet_core::http::send::{CloseHandle, QueryDataAvailable, ReadFile, SendRequestA, Sending};
use sake_wininet_core::http::transfer::{Exchanges, Line};
use sake_wininet_core::http::{Handles, Wire, handles, headers, options, query};

use crate::sakenet::Sakenet;

mod net;
mod url;

/// wininet の状態 (プロセスごと。`sake_windows::leaves` が持つ)。
#[derive(Debug, Default, Save)]
pub struct Wininet {
    /// InternetCrackUrl がフラグのあるときにポインタを返す入れ物の番地と大きさ。
    scratch: Option<(u32, u32)>,
    /// InternetOpen から HttpOpenRequest までのハンドル。
    handles: Handles,
    /// 要求の接続。
    exchanges: Exchanges,
    /// 通信で止まったことのあるスレッドごとの鈴。スレッドの終わりに返す。
    bells: sake_ordered::BTreeMap<kome::ThreadId, kome::ObjectId>,
}

sake::win::leaf::leaf!(Wininet, Wininet, beside Sakenet, hooks sake::win::leaf::Hooks { thread_ended: Some(net::thread_ended), ..sake::win::leaf::Hooks::NONE });

/// この DLL の関数の表。src/wininet/ の下の `static APIS` を全て並べる。
static TABLES: &[&[Api]] = &[&url::APIS, &HTTP];

static HTTP: [Api; 18] = [
    only_32_bit(api!(Wininet, "InternetOpenA", pure(wire) handles::open_a)),
    only_32_bit(api!(Wininet, "InternetOpenW", pure(wire) handles::open_w)),
    only_32_bit(api!(Wininet, "InternetConnectA", pure(wire) handles::connect_a)),
    only_32_bit(api!(Wininet, "InternetConnectW", pure(wire) handles::connect_w)),
    only_32_bit(api!(Wininet, "HttpOpenRequestA", pure(wire) handles::open_request_a)),
    only_32_bit(api!(Wininet, "HttpOpenRequestW", pure(wire) handles::open_request_w)),
    only_32_bit(api!(Wininet, "InternetCloseHandle", step(sending) CloseHandle)),
    only_32_bit(api!(Wininet, "HttpSendRequestA", step(sending) SendRequestA)),
    only_32_bit(api!(Wininet, "InternetReadFile", step(sending) ReadFile)),
    only_32_bit(api!(Wininet, "InternetQueryDataAvailable", step(sending) QueryDataAvailable)),
    only_32_bit(api!(Wininet, "HttpAddRequestHeadersA", pure(wire) headers::add_a)),
    only_32_bit(api!(Wininet, "HttpAddRequestHeadersW", pure(wire) headers::add_w)),
    only_32_bit(api!(Wininet, "HttpQueryInfoA", pure(asking) query::query_a)),
    only_32_bit(api!(Wininet, "HttpQueryInfoW", pure(asking) query::query_w)),
    only_32_bit(api!(Wininet, "InternetQueryOptionA", pure(asking) options::query_a)),
    only_32_bit(api!(Wininet, "InternetQueryOptionW", pure(asking) options::query_w)),
    only_32_bit(api!(Wininet, "InternetSetOptionA", pure(wire) options::set)),
    only_32_bit(api!(Wininet, "InternetSetOptionW", pure(wire) options::set)),
];

impl sake::win::ctx::SetsLastError for Wininet {}

/// ハンドルを扱う関数が借りる状態。
fn wire<'a>(ctx: &'a mut Ctx<'_, '_, Wininet>) -> Wire<'a> {
    let process = ctx.process();
    let (wininet, _, env) = ctx.parts();
    Wire { guest: Guest::new(env, process), handles: &mut wininet.handles }
}

/// 通信する関数が借りる状態。
fn sending<'a>(ctx: &'a mut Ctx<'_, '_, Wininet>) -> Sending<'a> {
    let process = ctx.process();
    let now = ctx.now().nanos();
    let (wininet, net, env) = ctx.neighbours();
    Sending {
        wire: Wire { guest: Guest::new(env, process), handles: &mut wininet.handles },
        exchanges: &mut wininet.exchanges,
        line: Line { net: net.wire(), process, now, changed: false },
    }
}

/// 問い合わせの関数が借りる状態。
fn asking<'a>(ctx: &'a mut Ctx<'_, '_, Wininet>) -> query::Asking<'a> {
    let process = ctx.process();
    let (wininet, core, env) = ctx.parts();
    query::Asking { wire: Wire { guest: Guest::new(env, process), handles: &mut wininet.handles }, code_page: core.code_page }
}

/// 32 ビットのプログラムの呼び出しだけを扱う行。
const fn only_32_bit(api: Api) -> Api {
    Api { widths: Widths::Narrow, ..api }
}
