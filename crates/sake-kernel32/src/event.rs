//! イベント (kernel32 の `CreateEvent*`・`OpenEvent*`・`SetEvent`・`ResetEvent`・`PulseEvent`)。作る・開く・閉じる規則は
//! [`sake::win::kernel32::named`] にある。

use sake::win::kernel32::namespace::namespace;
use sake_kernel32_core::sync::creators::{create_event_a, create_event_w, create_event_ex_a, create_event_ex_w, open_event_a, open_event_w};
use sake::win::api::{Api, Widths, api};
use sake::win::ctx::Ctx;
use sake_kernel32_core::wait::signals::{Signaling, pulse_event, reset_event, set_event};
use sake::win::kernel32::Kernel32;

/// 関数の表。
pub static APIS: [Api; 9] = [
    api!(Kernel32, "CreateEventA", pure(namespace) create_event_a),
    api!(Kernel32, "CreateEventW", pure(namespace) create_event_w),
    api!(Kernel32, "CreateEventExA", narrow pure(namespace) create_event_ex_a),
    api!(Kernel32, "CreateEventExW", narrow pure(namespace) create_event_ex_w),
    api!(Kernel32, "OpenEventA", narrow pure(namespace) open_event_a),
    api!(Kernel32, "OpenEventW", pure(namespace) open_event_w),
    api!(Kernel32, "SetEvent", pure(signaling) set_event),
    api!(Kernel32, "ResetEvent", pure(signaling) reset_event),
    Api { widths: Widths::Narrow, ..api!(Kernel32, "PulseEvent", pure(signaling) pulse_event) },
];

/// 合図する関数の借りる状態。
pub(crate) fn signaling<'a>(ctx: &'a mut Ctx<'_, '_, Kernel32>) -> Signaling<'a> {
    let process = ctx.process();
    let (_, core, env) = ctx.parts();
    Signaling { handles: &core.handles, world: env, process }
}

