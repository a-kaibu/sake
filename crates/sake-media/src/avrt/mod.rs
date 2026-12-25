//! avrt (音などの時間を守る仕事のスレッドの優先度) の関数と、その状態。

use sake_save::Save;

pub mod cases;
mod tasks;

/// avrt の状態 (プロセスごと。`sake_windows::leaves` が持つ)。
#[derive(Debug, Default, Save)]
pub struct Avrt {
    /// 仕事の組と、組に入ったスレッド。
    #[save(1)]
    tasks: tasks::Tasks,
}

sake::win::leaf::leaf!(Avrt, Avrt);

/// この DLL の関数の表。src/avrt/ の下の `static APIS` を全て並べる。
static TABLES: [&[sake::win::api::Api]; 1] = [
    &tasks::APIS,
];

impl sake::win::ctx::SetsLastError for Avrt {}
