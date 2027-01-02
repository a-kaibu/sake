//! ETW の提供者の関数。処理は [`sake_advapi32_core::etw`]。

use sake::win::api::{Api, api};
use sake::win::ctx::Ctx;
use sake::win::step::Guest;
use sake_advapi32_core::etw::calls::{
    Providing, event_activity_id_control, event_enabled, event_provider_enabled, event_register, event_set_information, event_unregister,
    event_write, event_write_ex, event_write_string, event_write_transfer,
};

use super::Advapi32;

pub(super) static APIS: [Api; 10] = [
    api!(Advapi32, "EventRegister", pure(providing) event_register),
    api!(Advapi32, "EventUnregister", pure(providing) event_unregister),
    api!(Advapi32, "EventSetInformation", pure(providing) event_set_information),
    api!(Advapi32, "EventEnabled", pure(providing) event_enabled),
    api!(Advapi32, "EventProviderEnabled", pure(providing) event_provider_enabled),
    api!(Advapi32, "EventWrite", pure(providing) event_write),
    api!(Advapi32, "EventWriteTransfer", pure(providing) event_write_transfer),
    api!(Advapi32, "EventWriteEx", pure(providing) event_write_ex),
    api!(Advapi32, "EventWriteString", pure(providing) event_write_string),
    api!(Advapi32, "EventActivityIdControl", pure(providing) event_activity_id_control),
];

/// ETW の提供者の関数の借りる状態。
fn providing<'a>(ctx: &'a mut Ctx<'_, '_, Advapi32>) -> Providing<'a> {
    let (process, thread) = (ctx.process(), ctx.thread());
    let (advapi, _, _, env) = ctx.layers();
    Providing { etw: &mut advapi.etw, guest: Guest::new(env, process), thread }
}
