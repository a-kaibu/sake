//! イベントログへ書く側の関数。処理は [`sake_advapi32_core::eventlog`]。

use sake::win::api::{Api, api};
use sake::win::ctx::Ctx;
use sake::win::step::Guest;
use sake_advapi32_core::eventlog::calls::{Ansi, Logging, Wide, deregister_event_source, register_event_source, report_event};

use super::Advapi32;

pub(super) static APIS: [Api; 5] = [
    api!(Advapi32, "RegisterEventSourceA", pure(logging) register_event_source::<Ansi>),
    api!(Advapi32, "RegisterEventSourceW", pure(logging) register_event_source::<Wide>),
    api!(Advapi32, "ReportEventA", pure(logging) report_event::<Ansi>),
    api!(Advapi32, "ReportEventW", pure(logging) report_event::<Wide>),
    api!(Advapi32, "DeregisterEventSource", pure(logging) deregister_event_source),
];

/// イベントログの関数の借りる状態。
fn logging<'a>(ctx: &'a mut Ctx<'_, '_, Advapi32>) -> Logging<'a> {
    let process = ctx.process();
    let (advapi, _, _, env) = ctx.layers();
    Logging { sources: &mut advapi.events, guest: Guest::new(env, process) }
}
