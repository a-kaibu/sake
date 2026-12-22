//! msacm32 (音の圧縮の管理) の関数と、その状態。

mod adpcm;
pub mod cases;
pub mod details;
pub mod driver;
mod format;
pub mod metrics;
mod needs;
pub mod own;
mod pcm;
pub mod stream;
pub mod suggest;
pub mod tags;

use std::collections::BTreeMap;

/// msacm32 の状態 (プロセスの [`crate::win::Windows`] の一部)。
#[derive(Debug, Default)]
pub struct Msacm32 {
    /// 駆動部の一覧を使ったか。
    loaded: bool,
    /// 開いている HACMDRIVER から、その駆動部へ。
    open: BTreeMap<u32, driver::Place>,
    /// 今までに作った HACMDRIVER の数。
    made: u32,
    /// 開いている HACMSTREAM から、その流れへ。
    streams: BTreeMap<u32, stream::Stream>,
    /// 今までに作った HACMSTREAM の数。
    streamed: u32,
    /// アプリが足した駆動部。鍵は足した順の番号。
    added: BTreeMap<u32, own::Added>,
    /// アプリが足した駆動部のうち、全てのプロセスのものの番号。並びの順。
    globals: Vec<u32>,
    /// 今までに足した駆動部の数。
    adds: u32,
    /// 開いている HACMDRIVER から、アプリが足した駆動部へ。
    opened_own: BTreeMap<u32, own::OpenOwn>,
    /// 開いている HACMSTREAM から、アプリが足した駆動部の流れへ。
    flows: BTreeMap<u32, own::OwnFlow>,
}

impl crate::win::ctx::DllState for Msacm32 {
    fn split(win: &mut crate::win::Windows) -> (&mut Self, &mut crate::win::Core) {
        (&mut win.msacm32, &mut win.core)
    }

    fn of(win: &crate::win::Windows) -> &Self {
        &win.msacm32
    }
}

/// この DLL の関数の表 ([`crate::win::api::Dll::Msacm32`] の [`crate::win::api::Dll::tables`])。win/msacm32/ の下の `static APIS` を全て並べる (sake-lint dll-layout)。
pub(in crate::win) static TABLES: [&[crate::win::api::Api]; 7] = [
    &details::APIS,
    &driver::APIS,
    &metrics::APIS,
    &own::APIS,
    &stream::APIS,
    &suggest::APIS,
    &tags::APIS,
];

impl crate::win::ctx::SetsLastError for Msacm32 {}
