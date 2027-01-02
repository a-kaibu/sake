//! wtsapi32 (端末のセッション) の関数の表と、状態を借りるビュー。処理は `sake-wtsapi32-core`。

use kome::ThreadId;
use sake::end::End;
use sake::win::state;
use sake::win::api::{Api, api};
use sake::win::ctx::Ctx;
use sake::win::step::{Arrived, Carried, Carry, Guest, Keep};
use sake_kernel32_core::sessions::Clock;
use sake_save::Save;
use sake_winapi::args::{Ansi, Wide};
use sake_user32::desk::Desk;
use sake_wtsapi32_core::ask::Block;
use sake_wtsapi32_core::server::{Close, Enumerate, Free, Open, Query, Querying, Servers, Serving};
use sake_wtsapi32_core::session::{self, Notifying, Registrations};
use std::fmt::Debug;

/// wtsapi32 の状態。
#[derive(Debug, Default, Save)]
pub struct Wtsapi32 {
    registrations: Registrations,
    servers: Servers,
}

sake::win::leaf::leaf!(Wtsapi32, Wtsapi32, over Desk);

/// この DLL の関数の表。
static TABLES: &[&[Api]] = &[&APIS];

static APIS: [Api; 10] = [
    api!(Wtsapi32, "WTSOpenServerA", step(serving) Open<Ansi>),
    api!(Wtsapi32, "WTSOpenServerW", step(serving) Open<Wide>),
    api!(Wtsapi32, "WTSCloseServer", step(serving) Close),
    api!(Wtsapi32, "WTSEnumerateSessionsA", step(querying) Enumerate<Ansi>),
    api!(Wtsapi32, "WTSEnumerateSessionsW", step(querying) Enumerate<Wide>),
    api!(Wtsapi32, "WTSQuerySessionInformationA", step(querying) Query<Ansi>),
    api!(Wtsapi32, "WTSQuerySessionInformationW", step(querying) Query<Wide>),
    api!(Wtsapi32, "WTSFreeMemory", step(serving) Free),
    api!(Wtsapi32, "WTSRegisterSessionNotification", pure(notifying) session::register),
    api!(Wtsapi32, "WTSUnRegisterSessionNotification", pure(notifying) session::unregister),
];

impl sake::win::ctx::SetsLastError for Wtsapi32 {}

/// サーバーの関数が借りる状態。
fn serving<'a>(ctx: &'a mut Ctx<'_, '_, Wtsapi32>) -> Serving<'a> {
    let process = ctx.process();
    let (wts, _, env) = ctx.parts();
    Serving { guest: Guest::new(env, process), servers: &mut wts.servers }
}

/// 一覧と問い合わせの関数が借りる状態。
fn querying<'a>(ctx: &'a mut Ctx<'_, '_, Wtsapi32>) -> Querying<'a> {
    let process = ctx.process();
    let (wts, core, env) = ctx.parts();
    let clock = Clock { started: core.process_created(), now: env.host.wall().utc };
    Querying { guest: Guest::new(env, process), servers: &wts.servers, clock }
}

/// 通知の登録の関数が借りる状態。ウィンドウの表は user32 のもの。
fn notifying<'a>(ctx: &'a mut Ctx<'_, '_, Wtsapi32>) -> Notifying<'a> {
    let thread: ThreadId = ctx.thread();
    let (wts, under, _, _) = ctx.layers();
    Notifying { registrations: &mut wts.registrations, windows: &under.user.windows, thread }
}

/// その場で済む頼みに、手続きの戻りが届いた。
const fn immediate<T>() -> Result<T, End> {
    Err(state("その場で済む頼みに、戻りが届いた"))
}

impl Carry<Wtsapi32> for Block {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, Wtsapi32>, keep: Keep<N>) -> Result<Carried<Option<u32>, N>, End> {
        let block = ctx.heap_alloc(self.size)?;
        Ok(Carried::Now(block, keep))
    }

    fn received(_: Arrived<'_>) -> Result<Option<u32>, End> {
        immediate()
    }
}
