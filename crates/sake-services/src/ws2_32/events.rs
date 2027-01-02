//! ws2_32 のイベントの関数の表の行。Windows の ws2_32 はこれらを kernel32 の同じ働きに渡すので、行は kernel32 の状態を借り、
//! 名前だけを ws2_32 に置く (guest/wsaevent.golden)。

use sake::win::api::{Api, Dll, api};
use sake::win::kernel32::namespace::namespace;
use sake::win::kernel32::releasing::releasing as closing;
use sake_kernel32::event::signaling;
use sake_kernel32::wait::gatherer;
use sake_kernel32_core::sync::creators::create_network_event;
use sake_kernel32_core::wait::calls::many::WaitForMultipleObjectsEx;
use sake_kernel32_core::wait::signals::{reset_event, set_event};
use sake_winfiles::releasing;

/// 関数の表。
pub static APIS: [Api; 5] = [
    Api { module: Dll::Ws2_32, ..api!(Kernel32, "WSACreateEvent", pure(namespace) create_network_event) },
    Api { module: Dll::Ws2_32, ..api!(Kernel32, "WSASetEvent", pure(signaling) set_event) },
    Api { module: Dll::Ws2_32, ..api!(Kernel32, "WSAResetEvent", pure(signaling) reset_event) },
    Api { module: Dll::Ws2_32, ..api!(Kernel32, "WSACloseEvent", pure(closing) releasing::close_handle) },
    Api { module: Dll::Ws2_32, ..api!(Kernel32, "WSAWaitForMultipleEvents", step(gatherer) WaitForMultipleObjectsEx) },
];
