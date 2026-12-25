//! uxtheme (視覚のテーマ) の関数と、その状態。

pub(super) mod button;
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
    /// "Button" の OpenThemeData を CloseThemeData より多く呼んだ数。
    pub(in crate::win) buttons: u32,
    /// 描画のバッファ。
    buffered: buffered::Buffered,
}

/// この DLL の関数の表 ([`crate::win::api::Dll::Uxtheme`] の [`crate::win::api::Dll::tables`])。win/uxtheme/ の下の `static APIS` を全て並べる。
pub(in crate::win) static TABLES: [&[crate::win::api::Api]; 3] = [
    &button::APIS,
    &buffered::APIS,
    &themes::APIS,
];

impl crate::win::ctx::SetsLastError for Uxtheme {}
