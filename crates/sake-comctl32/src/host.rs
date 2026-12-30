//! comctl32 が作るウィンドウの手続きの入口。Windows の comctl32 は export しないので、sake の DLL (sakecomctl32) の表に置く。
//! 状態は comctl32 のもの。

use sake::win::api::{Api, api};

use crate::comboex::combos;
use sake_comctl32_core::comboex::calls::ComboExProc;
use crate::propsheet::sheets;
use sake_comctl32_core::sheet::dialog::SheetProc;
use crate::rebar::rebars;
use sake_comctl32_core::rebar::calls::RebarProc;
use crate::status::bars;
use sake_comctl32_core::status::calls::StatusProc;
use crate::toolbar::bars as toolbar_bars;
use sake_comctl32_core::toolbar::calls::ToolbarProc;
use crate::tooltip::tips;
use sake_comctl32_core::tooltip::calls::TipProc;
use crate::tree::tree_view;
use sake_comctl32_core::tree::control::TreeProc;

sake::win::leaf::leaf!(Sakecomctl32);

/// 関数の表。
static TABLES: &[&[Api]] = &[&APIS];

/// comctl32 の手続き。
static APIS: [Api; 7] = [api!(Sakecomctl32, "PropSheetDlgProc", narrow step(sheets) SheetProc), api!(Sakecomctl32, "ToolbarProc", narrow step(toolbar_bars) ToolbarProc), api!(Sakecomctl32, "RebarProc", narrow step(rebars) RebarProc), api!(Sakecomctl32, "StatusProc", narrow step(bars) StatusProc), api!(Sakecomctl32, "ComboExProc", narrow step(combos) ComboExProc), api!(Sakecomctl32, "ToolTipProc", narrow step(tips) TipProc), api!(Sakecomctl32, "TreeProc", narrow step(tree_view) TreeProc)];
