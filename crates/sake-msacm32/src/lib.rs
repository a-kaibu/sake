//! msacm32 (音の圧縮の管理) の関数と、その状態。

#[cfg(flux)]
extern crate flux_core;

pub mod details;
pub mod driver;
mod format;
pub mod metrics;
mod needs;
pub mod own;
pub mod stream;
pub mod suggest;
pub mod tags;
mod view;

use sake_save::Save;
use sake_msacm32_core::state::handles::Handles;

use sake::end::End;
use sake::win::ctx::{Ctx, DllState as _};
use sake::win::leaf::{Continues, Departing, Hooks, enter};
use sake::win::{Reply, state};

/// msacm32 の状態 (プロセスの [`sake::win::Windows`] の一部)。
#[derive(Debug, Default, Save)]
pub struct Msacm32 {
    /// 開いたものと足したもの。
    handles: Handles,
}

/// 呼んだ手続きの続き。
#[derive(Debug, Save)]
pub enum Next {
    /// acmDriverEnum の続き。
    Enum {
        /// 呼び返しのアドレス。
        target: u32,
        /// 呼び返しに渡すデータ。
        instance: u32,
        /// 残りの駆動部の HACMDRIVERID と fdwSupport。
        rest: Vec<(u32, u32)>,
    },
    /// アプリが足した駆動部へ知らせた続き。
    Own(Box<own::run::Job>),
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
    keeps: |loans, process| Ok(Msacm32::lend(loans, process).ok_or(state("msacm32 の状態"))?.0.handles.keeps_drivers()),
    leave: |loans, process, at, departure| own::leave(&mut enter(loans, process, at)?, departure),
};

/// この DLL の関数の表。src/ の下の `static APIS` を全て並べる。
pub(crate) static TABLES: &[&[sake::win::api::Api]] = &[
    &details::APIS,
    &driver::APIS,
    &metrics::APIS,
    &own::APIS,
    &stream::APIS,
    &suggest::APIS,
    &tags::APIS,
];

impl sake::win::ctx::SetsLastError for Msacm32 {}
