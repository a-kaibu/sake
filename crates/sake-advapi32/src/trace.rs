//! 古い形の ETW の提供者の関数。処理は [`sake_advapi32_core::trace`]。

use sake::win::api::{Api, api};
use sake::win::ctx::Ctx;
use sake::win::step::Guest;
use sake_advapi32_core::trace::{
    Tracer, get_trace_enable_flags, get_trace_enable_level, get_trace_logger_handle, register_trace_guids, trace_event, unregister_trace_guids,
};

use super::Advapi32;

pub(super) static APIS: [Api; 6] = [
    api!(Advapi32, "RegisterTraceGuidsW", pure(tracer) register_trace_guids),
    api!(Advapi32, "UnregisterTraceGuids", pure(tracer) unregister_trace_guids),
    api!(Advapi32, "TraceEvent", pure(tracer) trace_event),
    api!(Advapi32, "GetTraceEnableLevel", pure(tracer) get_trace_enable_level),
    api!(Advapi32, "GetTraceEnableFlags", pure(tracer) get_trace_enable_flags),
    api!(Advapi32, "GetTraceLoggerHandle", pure(tracer) get_trace_logger_handle),
];

/// 追跡の関数の借りる状態。
fn tracer<'a>(ctx: &'a mut Ctx<'_, '_, Advapi32>) -> Tracer<'a> {
    let process = ctx.process();
    let (advapi, _, _, env) = ctx.layers();
    Tracer { providers: &mut advapi.providers, guest: Guest::new(env, process) }
}
