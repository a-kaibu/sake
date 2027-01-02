//! 資源を列挙する関数 (kernel32 の `EnumResourceTypes`・`EnumResourceNames`・`EnumResourceLanguages` の A・W 版) の表。処理は
//! [`sake_kernel32_core::resources::enumerate`] にある。

use sake::win::api::{Api, api};
use sake::win::args::{Ansi, Wide};
use sake::win::kernel32::images::modules;
use sake_kernel32_core::callbacks::Lists;
use sake_kernel32_core::resources::enumerate::calls::{EnumResourceLanguages, EnumResourceNames, EnumResourceTypes};

/// 資源を列挙する関数。
pub static APIS: [Api; 6] = [
    api!(Kernel32, "EnumResourceTypesA", narrow step(modules) Lists<EnumResourceTypes<Ansi>>),
    api!(Kernel32, "EnumResourceTypesW", narrow step(modules) Lists<EnumResourceTypes<Wide>>),
    api!(Kernel32, "EnumResourceNamesA", narrow step(modules) Lists<EnumResourceNames<Ansi>>),
    api!(Kernel32, "EnumResourceNamesW", narrow step(modules) Lists<EnumResourceNames<Wide>>),
    api!(Kernel32, "EnumResourceLanguagesA", narrow step(modules) Lists<EnumResourceLanguages<Ansi>>),
    api!(Kernel32, "EnumResourceLanguagesW", narrow step(modules) Lists<EnumResourceLanguages<Wide>>),
];
