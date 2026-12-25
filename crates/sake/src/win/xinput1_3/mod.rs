//! XInput 1.3 (xinput1_3.dll) の関数の表。状態と決まりは XInput 1.4 ([`super::xinput1_4`]) と同じ。

pub mod api;

/// この DLL の関数の表 ([`crate::win::api::Dll::Xinput1_3`] の [`crate::win::api::Dll::tables`])。win/xinput1_3/ の下の `static APIS` を全て並べる (sake-lint dll-layout)。
pub(in crate::win) static TABLES: [&[crate::win::api::Api]; 1] = [
    &api::APIS,
];
