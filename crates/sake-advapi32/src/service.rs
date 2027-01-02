//! サービスの関数。処理は [`sake_advapi32_core::service`]。

use sake::win::api::{Api, api};
use sake::win::ctx::Ctx;
use sake::win::step::Guest;
use sake_advapi32_core::service::calls::{
    Ansi, Controlling, Wide, close_service_handle, control_service, create_service, delete_service, open_sc_manager,
    open_service, query_service_status, query_service_status_ex, register_service_ctrl_handler, set_service_status,
    start_service, start_service_ctrl_dispatcher,
};

use super::Advapi32;

pub(super) static APIS: [Api; 18] = [
    api!(Advapi32, "OpenSCManagerA", pure(controlling) open_sc_manager::<Ansi>),
    api!(Advapi32, "OpenSCManagerW", pure(controlling) open_sc_manager::<Wide>),
    api!(Advapi32, "OpenServiceA", pure(controlling) open_service::<Ansi>),
    api!(Advapi32, "OpenServiceW", pure(controlling) open_service::<Wide>),
    api!(Advapi32, "CreateServiceA", pure(controlling) create_service::<Ansi>),
    api!(Advapi32, "CreateServiceW", pure(controlling) create_service::<Wide>),
    api!(Advapi32, "CloseServiceHandle", pure(controlling) close_service_handle),
    api!(Advapi32, "QueryServiceStatus", pure(controlling) query_service_status),
    api!(Advapi32, "QueryServiceStatusEx", pure(controlling) query_service_status_ex),
    api!(Advapi32, "ControlService", pure(controlling) control_service),
    api!(Advapi32, "DeleteService", pure(controlling) delete_service),
    api!(Advapi32, "StartServiceA", pure(controlling) start_service),
    api!(Advapi32, "StartServiceW", pure(controlling) start_service),
    api!(Advapi32, "SetServiceStatus", pure(controlling) set_service_status),
    api!(Advapi32, "StartServiceCtrlDispatcherA", pure(controlling) start_service_ctrl_dispatcher),
    api!(Advapi32, "StartServiceCtrlDispatcherW", pure(controlling) start_service_ctrl_dispatcher),
    api!(Advapi32, "RegisterServiceCtrlHandlerA", pure(controlling) register_service_ctrl_handler),
    api!(Advapi32, "RegisterServiceCtrlHandlerW", pure(controlling) register_service_ctrl_handler),
];

/// サービスの関数の借りる状態。
fn controlling<'a>(ctx: &'a mut Ctx<'_, '_, Advapi32>) -> Controlling<'a> {
    let process = ctx.process();
    let (advapi, _, _, env) = ctx.layers();
    Controlling { services: &mut advapi.services, guest: Guest::new(env, process) }
}
