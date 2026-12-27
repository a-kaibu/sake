//! dwmapi (デスクトップの合成) の関数。

use sake_save::Save;
use sake_user32::desk::Desk;

pub mod cases;
mod attribute;
mod colorization;

/// dwmapi の状態 (プロセスごと。`sake_windows::leaves` が持つ)。窓の色は利用者の設定で、プロセスの中では変わらないので自分の状態を持たない。
#[derive(Debug, Default, Save)]
pub struct Dwmapi;

sake::win::leaf::leaf!(Dwmapi, Dwmapi, over Desk);

impl sake::win::ctx::SetsLastError for Dwmapi {}

/// この DLL の関数の表。src/dwmapi/ の下の `static APIS` を全て並べる。
static TABLES: &[&[sake::win::api::Api]] = &[
    &attribute::APIS,
    &colorization::APIS,
];
