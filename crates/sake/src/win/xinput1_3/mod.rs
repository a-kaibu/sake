//! XInput 1.3 (xinput1_3.dll) の関数の表。状態と決まりは XInput 1.4 ([`super::xinput1_4`]) と同じ。

pub mod api;

crate::win::leaf::leaf!(Xinput1_3);

/// この DLL の関数の表。win/xinput1_3/ の下の `static APIS` を全て並べる。
static TABLES: [&[crate::win::api::Api]; 1] = [
    &api::APIS,
];
