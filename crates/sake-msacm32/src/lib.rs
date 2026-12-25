//! msacm32 (音の圧縮の管理) の関数と、その状態。

#[cfg(flux)]
extern crate flux_core;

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

use sake_save::Save;
use std::collections::BTreeMap;

use sake::end::End;
use sake::win::ctx::{Ctx, DllState as _};
use sake::win::leaf::{Continues, Departing, Hooks, enter};
use sake::win::{Reply, state};

/// msacm32 の状態 (プロセスの [`sake::win::Windows`] の一部)。
#[derive(Debug, Default, Save)]
pub struct Msacm32 {
    /// 駆動部の一覧を使ったか。
    #[save(1)]
    loaded: bool,
    /// 開いている HACMDRIVER から、その駆動部へ。
    #[save(2)]
    open: BTreeMap<u32, driver::Place>,
    /// 今までに作った HACMDRIVER の数。
    #[save(3)]
    made: u32,
    /// 開いている HACMSTREAM から、その流れへ。
    #[save(4)]
    streams: BTreeMap<u32, stream::Stream>,
    /// 今までに作った HACMSTREAM の数。
    #[save(5)]
    streamed: u32,
    /// アプリが足した駆動部。鍵は足した順の番号。
    #[save(6)]
    added: BTreeMap<u32, own::Added>,
    /// アプリが足した駆動部のうち、全てのプロセスのものの番号。並びの順。
    #[save(7)]
    globals: Vec<u32>,
    /// 今までに足した駆動部の数。
    #[save(8)]
    adds: u32,
    /// 開いている HACMDRIVER から、アプリが足した駆動部へ。
    #[save(9)]
    opened_own: BTreeMap<u32, own::OpenOwn>,
    /// 開いている HACMSTREAM から、アプリが足した駆動部の流れへ。
    #[save(10)]
    flows: BTreeMap<u32, own::OwnFlow>,
}

/// 呼んだ手続きの続き。
#[derive(Debug, Save)]
pub enum Next {
    /// acmDriverEnum の続き。
    #[save(1)]
    Enum {
        /// 呼び返しのアドレス。
        #[save(1)]
        target: u32,
        /// 呼び返しに渡すデータ。
        #[save(2)]
        instance: u32,
        /// 残りの駆動部の HACMDRIVERID と fdwSupport。
        #[save(3)]
        rest: Vec<(u32, u32)>,
    },
    /// アプリが足した駆動部へ知らせた続き。
    #[save(2)]
    Own(#[save(1)] Box<own::run::Job>),
}

impl Continues for Msacm32 {
    #[flux_rs::spec(fn(&mut Ctx<Msacm32>, Next, u32, &[Vec<u8>]) -> Result<Reply, End>)]
    fn returned(ctx: &mut Ctx<'_, '_, Self>, next: Next, result: u32, contents: &[Vec<u8>]) -> Result<Reply, End> {
        match next {
            Next::Enum { target, instance, rest } => driver::returned(ctx, target, instance, rest, result),
            Next::Own(job) => own::run::returned(ctx, *job, result, contents),
        }
    }
}

sake::win::leaf::leaf!(Msacm32, Msacm32, continues Next, hooks Hooks { departing: Some(DEPARTING), ..Hooks::NONE });

/// 終わるプロセスに残った駆動部の片付け。
const DEPARTING: Departing = Departing {
    keeps: |loans, process| Ok(Msacm32::lend(loans, process).ok_or(state("msacm32 の状態"))?.0.keeps_drivers()),
    leave: |loans, process, at, departure| own::leave(&mut enter(loans, process, at)?, departure),
};

/// この DLL の関数の表。src/ の下の `static APIS` を全て並べる。
pub(crate) static TABLES: [&[sake::win::api::Api]; 7] = [
    &details::APIS,
    &driver::APIS,
    &metrics::APIS,
    &own::APIS,
    &stream::APIS,
    &suggest::APIS,
    &tags::APIS,
];

impl sake::win::ctx::SetsLastError for Msacm32 {}
