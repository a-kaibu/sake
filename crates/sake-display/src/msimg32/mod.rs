//! msimg32 の関数と、その状態。
//!
//! AlphaBlend・TransparentBlt・GradientFill は、gdi32 の GdiAlphaBlend・GdiTransparentBlt・GdiGradientFill と同じ答えを返す
//! (Windows 実機 guest/msimg.golden は同じ引数の二つを並べて測った)。

use sake::win::gdi32::Gdi;
use sake_save::Save;

mod blend;
mod needs;

/// msimg32 の状態 (プロセスごと。`sake_windows::leaves` が持つ)。関数は全て gdi32 の状態を使うので、自分の物は無い。
#[derive(Debug, Default, Save)]
pub struct Msimg32;

sake::win::leaf::leaf!(Msimg32, Msimg32, over Gdi);

/// この DLL の関数の表。src/msimg32/ の下の `static APIS` を全て並べる。
static TABLES: [&[sake::win::api::Api]; 1] = [
    &blend::APIS,
];
