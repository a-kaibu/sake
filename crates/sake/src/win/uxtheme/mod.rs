//! uxtheme (視覚のテーマ) の関数と、その状態。

pub(super) mod buffered;
pub mod cases;
mod needs;
pub(super) mod themes;

/// uxtheme の状態 (プロセスの [`crate::win::Windows`] の一部。プロセスごと)。
#[derive(Debug, Default)]
pub struct Uxtheme {
    /// プロセスで IsAppThemed を呼んだか (最初の呼び出しだけが FALSE を返す。Windows 実機 guest/uxtheme.golden)。
    pub(in crate::win) app_asked: bool,
    /// プロセスで IsAppThemed より前に uxtheme の他の関数を呼んだか (その後の最初の IsAppThemed は測っていない)。
    pub(in crate::win) other_asked: bool,
    /// 描画のバッファ。
    buffered: buffered::Buffered,
}

impl crate::win::ctx::DllState for Uxtheme {
    fn split(win: &mut crate::win::Windows) -> (&mut Self, &mut crate::win::Core) {
        (&mut win.uxtheme, &mut win.core)
    }

    fn of(win: &crate::win::Windows) -> &Self {
        &win.uxtheme
    }
}

/// この DLL の関数の表 ([`crate::win::api::Dll::Uxtheme`] の [`crate::win::api::Dll::tables`])。win/uxtheme/ の下の `static APIS` を全て並べる (sake-lint dll-layout)。
pub(in crate::win) static TABLES: [&[crate::win::api::Api]; 2] = [
    &buffered::APIS,
    &themes::APIS,
];

impl crate::win::ctx::SetsLastError for Uxtheme {}
