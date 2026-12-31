//! shell32 が作るウィンドウの手続きの入口。Windows の shell32 は export しないので、sake の DLL (sakeshell32) の表に置く。
//! 状態は shell32 のもの。

use sake::win::api::{Api, api};
use sake_shell32_core::browse::BrowseProc;

use crate::shell32::browse::boxes;

sake::win::leaf::leaf!(Sakeshell32);

/// 関数の表。
static TABLES: &[&[Api]] = &[&APIS];

/// shell32 の手続き。
static APIS: [Api; 1] = [api!(Sakeshell32, "BrowseDlgProc", narrow step(boxes) BrowseProc)];
