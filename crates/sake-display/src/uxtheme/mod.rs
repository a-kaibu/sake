//! uxtheme (視覚のテーマ) の関数と、その状態。

use sake_gdi32::Gdi;
use sake_save::Save;

pub(super) mod button;
pub(super) mod buffered;
pub mod cases;
mod needs;
pub(super) mod themes;

/// uxtheme の状態 (プロセスごと。`sake_windows::leaves` が持つ)。
#[derive(Debug, Default, Save)]
pub struct Uxtheme {
    /// プロセスで IsAppThemed を呼んだか (最初の呼び出しだけが FALSE を返す。Windows 実機 guest/uxtheme.golden)。
    #[save(1)]
    pub(crate) app_asked: bool,
    /// プロセスで IsAppThemed より前に uxtheme の他の関数を呼んだか (その後の最初の IsAppThemed は測っていない)。
    #[save(2)]
    pub(crate) other_asked: bool,
    /// "Button" の OpenThemeData を CloseThemeData より多く呼んだ数。
    #[save(3)]
    pub(crate) buttons: u32,
    /// "Progress" の OpenThemeData を CloseThemeData より多く呼んだ数。
    #[save(5, absent = 0)]
    pub(crate) bars: u32,
    /// 描画のバッファ。
    #[save(4)]
    buffered: buffered::Buffered,
}

sake::win::leaf::leaf!(Uxtheme, Uxtheme, over Gdi);

/// この DLL の関数の表。src/uxtheme/ の下の `static APIS` を全て並べる。
static TABLES: [&[sake::win::api::Api]; 3] = [
    &button::APIS,
    &buffered::APIS,
    &themes::APIS,
];

impl sake::win::ctx::SetsLastError for Uxtheme {}
