//! msacm32 (音の圧縮の管理) の関数と、その状態。

mod adpcm;
pub mod cases;
pub mod driver;
mod format;
mod needs;
mod pcm;
pub mod stream;

use std::collections::BTreeMap;

/// msacm32 の状態 (プロセスの [`crate::win::Windows`] の一部)。
#[derive(Debug, Default)]
pub struct Msacm32 {
    /// 開いている HACMDRIVER から、駆動部の表の番号へ。
    open: BTreeMap<u32, usize>,
    /// 今までに作った HACMDRIVER の数。
    made: u32,
    /// 開いている HACMSTREAM から、その流れへ。
    streams: BTreeMap<u32, stream::Stream>,
    /// 今までに作った HACMSTREAM の数。
    streamed: u32,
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
pub(in crate::win) static TABLES: [&[crate::win::api::Api]; 2] = [
    &driver::APIS,
    &stream::APIS,
];

impl crate::win::ctx::SetsLastError for Msacm32 {}
