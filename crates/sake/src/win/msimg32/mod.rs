//! msimg32 の関数と、その状態。
//!
//! AlphaBlend・TransparentBlt・GradientFill は、gdi32 の GdiAlphaBlend・GdiTransparentBlt・GdiGradientFill と同じ答えを返す
//! (Windows 実機 guest/msimg.golden は同じ引数の二つを並べて測った)。

mod blend;
mod needs;

/// msimg32 の状態 (プロセスの [`crate::win::Windows`] の一部)。関数は全て gdi32 の状態を使うので、自分の物は無い。
#[derive(Debug, Default)]
pub struct Msimg32;

crate::win::leaf::leaf!(Msimg32, Msimg32);

/// この DLL の関数の表。win/msimg32/ の下の `static APIS` を全て並べる。
static TABLES: [&[crate::win::api::Api]; 1] = [
    &blend::APIS,
];
