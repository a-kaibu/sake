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
    /// テーマの有無の問いと暗い色。
    pub(crate) themes: sake_uxtheme_core::themes::Themes,
    /// "Button" の OpenThemeData を CloseThemeData より多く呼んだ数。
    pub(crate) buttons: u32,
    /// "Progress" の OpenThemeData を CloseThemeData より多く呼んだ数。
    pub(crate) bars: u32,
    /// 描画のバッファ。
    buffered: buffered::Buffered,
}

sake::win::leaf::leaf!(Uxtheme, Uxtheme, over Gdi);

/// この DLL の関数の表。src/uxtheme/ の下の `static APIS` を全て並べる。
static TABLES: &[&[sake::win::api::Api]] = &[
    &button::APIS,
    &buffered::APIS,
    &buffered::asking::APIS,
    &buffered::pixels::APIS,
    &themes::APIS,
];

impl sake::win::ctx::SetsLastError for Uxtheme {}
