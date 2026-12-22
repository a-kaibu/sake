//! xaudio2_9.dll の関数の表。X3DAudio の計算は [`super::x3daudio1_7`] と同じ手順を SSE2 で行う。

pub(in crate::win) mod x3d;

/// この DLL の関数の表 ([`crate::win::api::Dll::Xaudio2_9`] の [`crate::win::api::Dll::tables`])。win/xaudio2_9/ の下の `static APIS` を全て並べる (sake-lint dll-layout)。
pub(in crate::win) static TABLES: [&[crate::win::api::Api]; 1] = [
    &x3d::APIS,
];
