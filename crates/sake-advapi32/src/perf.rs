//! 性能カウンターの関数。処理は [`sake_advapi32_core::perf`]。

use sake::win::api::{Api, api};
use sake::win::ctx::Ctx;
use sake::win::step::Guest;
use sake_advapi32_core::perf::instance::{CreateInstance, DeleteInstance, set_counter_ref_value, set_ulong_counter_value, set_ulong_long_counter_value};
use sake_advapi32_core::perf::provider::{Providing, StopProvider, set_counter_set_info, start_provider, start_provider_ex};
use sake_advapi32_core::perf::query::{Consuming, add_counters, close_query_handle, open_query_handle, query_counter_data};

use super::Advapi32;

pub(super) static APIS: [Api; 13] = [
    api!(Advapi32, "PerfStartProvider", pure(providing) start_provider),
    api!(Advapi32, "PerfStartProviderEx", pure(providing) start_provider_ex),
    api!(Advapi32, "PerfStopProvider", step(providing) StopProvider),
    api!(Advapi32, "PerfSetCounterSetInfo", pure(providing) set_counter_set_info),
    api!(Advapi32, "PerfCreateInstance", step(providing) CreateInstance),
    api!(Advapi32, "PerfDeleteInstance", step(providing) DeleteInstance),
    api!(Advapi32, "PerfSetCounterRefValue", pure(providing) set_counter_ref_value),
    api!(Advapi32, "PerfSetULongCounterValue", pure(providing) set_ulong_counter_value),
    api!(Advapi32, "PerfSetULongLongCounterValue", pure(providing) set_ulong_long_counter_value),
    api!(Advapi32, "PerfOpenQueryHandle", pure(consuming) open_query_handle),
    api!(Advapi32, "PerfCloseQueryHandle", pure(consuming) close_query_handle),
    api!(Advapi32, "PerfAddCounters", pure(consuming) add_counters),
    api!(Advapi32, "PerfQueryCounterData", pure(consuming) query_counter_data),
];

/// 提供側の関数の借りる状態。
fn providing<'a>(ctx: &'a mut Ctx<'_, '_, Advapi32>) -> Providing<'a> {
    let process = ctx.process();
    let (advapi, _, _, env) = ctx.layers();
    Providing { perf: &mut advapi.perf, guest: Guest::new(env, process) }
}

/// 利用側の関数の借りる状態。時計は呼ばれたときの値。
fn consuming<'a>(ctx: &'a mut Ctx<'_, '_, Advapi32>) -> Consuming<'a> {
    let count = sake_kernel32::clock::performance_count(ctx.now());
    let utc = ctx.env().host.wall().utc;
    let process = ctx.process();
    let (advapi, _, _, env) = ctx.layers();
    Consuming { perf: &mut advapi.perf, count, utc, guest: Guest::new(env, process) }
}
