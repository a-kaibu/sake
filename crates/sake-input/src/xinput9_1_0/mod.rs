//! XInput 9.1.0 (xinput9_1_0.dll) の関数の表。状態と決まりは XInput 1.4 ([`super::xinput1_4`]) と同じ。

pub mod api;

sake::win::leaf::leaf!(Xinput9_1_0);

/// この DLL の関数の表。src/xinput9_1_0/ の下の `static APIS` を全て並べる。
static TABLES: [&[sake::win::api::Api]; 1] = [
    &api::APIS,
];
