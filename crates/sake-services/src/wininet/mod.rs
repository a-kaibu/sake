//! wininet の関数の表と、状態を借りるビュー。処理は `sake-wininet-core`。

use sake::win::api::{Api, api};
use sake::win::ctx::Ctx;
use sake::win::step::Guest;
use sake_save::Save;
use crate::sakenet::Web;
use sake_wininet_core::cookie::calls::{self, Cookies};
use sake_wininet_core::time::{self, Timing};
use sake_wininet_core::http::send::{CloseHandle, OpenUrlA, OpenUrlW, QueryDataAvailable, ReadFile, SendRequestA, Sending};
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
static TABLES: &[&[Api]] = &[&url::APIS, &HTTP, &COOKIES];

static COOKIES: [Api; 10] = [
    api!(Wininet, "InternetSetCookieA", pure(cookies) calls::set_a),
    api!(Wininet, "InternetSetCookieW", pure(cookies) calls::set_w),
    api!(Wininet, "InternetSetCookieExA", pure(cookies) calls::set_ex_a),
    api!(Wininet, "InternetSetCookieExW", pure(cookies) calls::set_ex_w),
    api!(Wininet, "InternetGetCookieA", pure(cookies) calls::get_a),
    api!(Wininet, "InternetGetCookieW", pure(cookies) calls::get_w),
    api!(Wininet, "InternetGetCookieExA", pure(cookies) calls::get_ex_a),
    api!(Wininet, "InternetGetCookieExW", pure(cookies) calls::get_ex_w),
    api!(Wininet, "InternetTimeToSystemTimeA", pure(timing) time::time_a),
    api!(Wininet, "InternetTimeToSystemTimeW", pure(timing) time::time_w),
];

static HTTP: [Api; 20] = [
    api!(Wininet, "InternetOpenA", pure(wire) handles::open_a),
    api!(Wininet, "InternetOpenW", pure(wire) handles::open_w),
    api!(Wininet, "InternetConnectA", pure(wire) handles::connect_a),
    api!(Wininet, "InternetConnectW", pure(wire) handles::connect_w),
    api!(Wininet, "HttpOpenRequestA", pure(wire) handles::open_request_a),
    api!(Wininet, "HttpOpenRequestW", pure(wire) handles::open_request_w),
    api!(Wininet, "InternetCloseHandle", step(sending) CloseHandle),
    api!(Wininet, "HttpSendRequestA", step(sending) SendRequestA),
    api!(Wininet, "InternetOpenUrlA", step(sending) OpenUrlA),
    api!(Wininet, "InternetOpenUrlW", step(sending) OpenUrlW),
    api!(Wininet, "InternetReadFile", step(sending) ReadFile),
    api!(Wininet, "InternetQueryDataAvailable", step(sending) QueryDataAvailable),
    api!(Wininet, "HttpAddRequestHeadersA", pure(wire) headers::add_a),
    api!(Wininet, "HttpAddRequestHeadersW", pure(wire) headers::add_w),
    api!(Wininet, "HttpQueryInfoA", pure(asking) query::query_a),
    api!(Wininet, "HttpQueryInfoW", pure(asking) query::query_w),
    api!(Wininet, "InternetQueryOptionA", pure(asking) options::query_a),
    api!(Wininet, "InternetQueryOptionW", pure(asking) options::query_w),
    api!(Wininet, "InternetSetOptionA", pure(wire) options::set_a),
    api!(Wininet, "InternetSetOptionW", pure(wire) options::set_w),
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
    let wall = env.host.wall().utc;
    let Web { machine: net, jar, vault, cache } = net.web();
    Sending {
        wire: Wire { guest: Guest::new(env, process), handles: &mut wininet.handles },
        exchanges: &mut wininet.exchanges,
        line: Line { net, process, now, changed: false },
        jar,
        vault,
        cache,
        wall,
    }
}

/// Cookie の関数が借りる状態。
fn cookies<'a>(ctx: &'a mut Ctx<'_, '_, Wininet>) -> Cookies<'a> {
    let process = ctx.process();
    let (_, net, env) = ctx.neighbours();
    let now = env.host.wall().utc;
    Cookies { guest: Guest::new(env, process), jar: net.web().jar, process, now }
}

/// 日時の関数が借りる状態。
fn timing<'a>(ctx: &'a mut Ctx<'_, '_, Wininet>) -> Timing<'a> {
    let process = ctx.process();
    let (_, _, env) = ctx.parts();
    let now = env.host.wall().utc;
    Timing { guest: Guest::new(env, process), now }
}

/// 問い合わせの関数が借りる状態。
fn asking<'a>(ctx: &'a mut Ctx<'_, '_, Wininet>) -> query::Asking<'a> {
    let process = ctx.process();
    let (wininet, core, env) = ctx.parts();
    query::Asking { wire: Wire { guest: Guest::new(env, process), handles: &mut wininet.handles }, code_page: core.code_page }
}
