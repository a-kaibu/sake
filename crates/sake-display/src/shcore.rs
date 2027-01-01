//! shcore (画面の DPI) の関数の表。処理は [`sake_user32_core::monitors::scale`]。

use sake::win::api::{Api, api};
use sake::win::step::guest;
use sake_save::Save;
use sake_user32_core::monitors::scale::{get_dpi_for_monitor, get_scale_factor_for_monitor};

/// shcore の状態 (プロセスごと。`sake_windows::leaves` が持つ)。DPI はプロセスごとに変わらないので、自分の状態を持たない。
#[derive(Debug, Default, Save)]
pub struct Shcore;

sake::win::leaf::leaf!(Shcore, Shcore);

impl sake::win::ctx::SetsLastError for Shcore {}

/// この DLL の関数の表。
static TABLES: &[&[Api]] = &[&APIS];

/// 画面の DPI の関数。
static APIS: [Api; 2] = [
    api!(Shcore, "GetDpiForMonitor", pure(guest::<Shcore>) get_dpi_for_monitor),
    api!(Shcore, "GetScaleFactorForMonitor", pure(guest::<Shcore>) get_scale_factor_for_monitor),
];
