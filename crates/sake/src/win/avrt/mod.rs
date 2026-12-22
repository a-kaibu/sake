//! avrt (音などの時間を守る仕事のスレッドの優先度) の関数と、その状態。

pub mod cases;
mod tasks;

/// avrt の状態 (プロセスの [`crate::win::Windows`] の一部)。
#[derive(Debug, Default)]
pub struct Avrt {
    /// 仕事の組と、組に入ったスレッド。
    tasks: tasks::Tasks,
}

impl crate::win::ctx::DllState for Avrt {
    fn split(win: &mut crate::win::Windows) -> (&mut Self, &mut crate::win::Core) {
        (&mut win.avrt, &mut win.core)
    }

    fn of(win: &crate::win::Windows) -> &Self {
        &win.avrt
    }
}

/// この DLL の関数の表 ([`crate::win::api::Dll::Avrt`] の [`crate::win::api::Dll::tables`])。win/avrt/ の下の `static APIS` を全て並べる (sake-lint dll-layout)。
pub(in crate::win) static TABLES: [&[crate::win::api::Api]; 1] = [
    &tasks::APIS,
];

impl crate::win::ctx::SetsLastError for Avrt {}
