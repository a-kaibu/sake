//! クラスのオブジェクトの作成の表の行 (処理は [`sake_ole32_core::activate`]) と、代理の権利 (`CoSetProxyBlanket`)。

use sake::win::api::{Api, api};
use sake::win::ole32::registry::registry;
use sake_ole32_core::activate::CoCreateInstance;
use sake_ole32_core::wmi::calls::co_set_proxy_blanket;

use crate::porter::Porter;
use crate::wmi::instruments;

/// クラスのオブジェクトの作成の関数。
pub static APIS: [Api; 2] = [
    api!(Ole32, "CoCreateInstance", narrow step(registry, via Porter) CoCreateInstance),
    api!(Ole32, "CoSetProxyBlanket", narrow pure(instruments) co_set_proxy_blanket),
];
