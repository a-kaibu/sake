//! xaudio2_9.dll の関数の表。X3DAudio の計算は [`super::x3daudio1_7`] と同じ手順を SSE2 で行う。

pub(crate) mod x3d;

sake::win::leaf::leaf!(Xaudio2_9);

/// この DLL の関数の表。src/xaudio2_9/ の下の `static APIS` を全て並べる。
static TABLES: [&[sake::win::api::Api]; 1] = [
    &x3d::APIS,
];
