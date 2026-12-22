//! version の関数と、その状態。

pub mod cases;
pub(super) mod fileversion;
pub(in crate::win) mod dllversion;
mod needs;
pub(super) mod otherfile;

/// 読み込み中のファイルの版の情報の問い合わせ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct VersionRead {
    /// 関数の名前。
    api: &'static str,
    /// 問い合わせ。
    query: fileversion::Query,
}

/// version の状態 (プロセスの [`crate::win::Windows`] の一部)。
#[derive(Debug, Default)]
pub struct Version {
    /// 版の情報を読んでいるファイルの問い合わせ (要求の番号ごと、[`crate::win::Whole::VersionInfo`])。
    pub(crate) reads: std::collections::BTreeMap<kome::IoId, VersionRead>,
}

impl crate::win::ctx::DllState for Version {
    fn split(win: &mut crate::win::Windows) -> (&mut Self, &mut crate::win::Core) {
        (&mut win.version, &mut win.core)
    }

    fn of(win: &crate::win::Windows) -> &Self {
        &win.version
    }
}

/// この DLL の関数の表 ([`crate::win::api::Dll::Version`] の [`crate::win::api::Dll::tables`])。win/version/ の下の `static APIS` を全て並べる (sake-lint dll-layout)。
pub(in crate::win) static TABLES: [&[crate::win::api::Api]; 1] = [
    &fileversion::APIS,
];

impl crate::win::ctx::SetsLastError for Version {}
