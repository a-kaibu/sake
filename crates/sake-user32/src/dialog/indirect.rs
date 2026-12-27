//! メモリのテンプレートからダイアログを開く関数。

use super::{Mode, open};
use super::super::{Encoding, Hwnd};
use crate::User;
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::args::{Hinstance, Param};
use sake::win::ctx::Ctx;

/// # 契約
/// - 拒む: 壊れたか読めないテンプレート、[`dialog_box_param_a`] のテンプレートの拒むもの
/// - 後: ゲストのメモリのテンプレートを読める所まで読み、[`dialog_box_param_a`] の資源のテンプレートと同じに開く。モジュールは引かない (NULL のままの GWL_HINSTANCE になる) @test(sake::guests dlgindirect::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — テンプレートを読むか、フォントを作った後で止まる
#[flux_rs::spec(fn(&mut Ctx<User>, (Hinstance, Va, Hwnd, Va, Param)) -> Result<Reply, End>)]
pub(super) fn dialog_box_indirect_param_a(ctx: &mut Ctx<'_, '_, User>, (instance, template, owner, dlgproc, param): (Hinstance, Va, Hwnd, Va, Param)) -> Result<Reply, End> {
    let bytes = super::super::menu::resource::readable(ctx, template.get())?;
    open(ctx, "DialogBoxIndirectParamA", (Mode::Modal, Encoding::Ansi), &bytes, (instance, owner, dlgproc, param))
}

/// # 契約
/// - 拒む: 壊れたか読めないテンプレート、[`create_dialog_param_a`] のテンプレートと持ち主の拒むもの
/// - 後: ゲストのメモリのテンプレートを読める所まで読み、[`create_dialog_param_a`] の資源のテンプレートと同じに作る @test(sake::guests dlgcreateindirect::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — テンプレートを読むか、フォントを作った後で止まる
#[flux_rs::spec(fn(&mut Ctx<User>, (Hinstance, Va, Hwnd, Va, Param)) -> Result<Reply, End>)]
pub(super) fn create_dialog_indirect_param_a(ctx: &mut Ctx<'_, '_, User>, (instance, template, owner, dlgproc, param): (Hinstance, Va, Hwnd, Va, Param)) -> Result<Reply, End> {
    let bytes = super::super::menu::resource::readable(ctx, template.get())?;
    open(ctx, "CreateDialogIndirectParamA", (Mode::Modeless, Encoding::Ansi), &bytes, (instance, owner, dlgproc, param))
}

/// # 契約
/// - 拒む: [`create_dialog_indirect_param_a`] の拒むもの
/// - 後: ダイアログとテンプレートの子を Unicode の窓にする他は [`create_dialog_indirect_param_a`] と同じ (PropertySheetW のページ、guest/sheetwide.golden) @test(sake::guests sheetwide::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — テンプレートを読むか、フォントを作った後で止まる
#[flux_rs::spec(fn(&mut Ctx<User>, (Hinstance, Va, Hwnd, Va, Param)) -> Result<Reply, End>)]
pub(super) fn create_dialog_indirect_param_w(ctx: &mut Ctx<'_, '_, User>, (instance, template, owner, dlgproc, param): (Hinstance, Va, Hwnd, Va, Param)) -> Result<Reply, End> {
    let bytes = super::super::menu::resource::readable(ctx, template.get())?;
    open(ctx, "CreateDialogIndirectParamW", (Mode::Modeless, Encoding::Wide), &bytes, (instance, owner, dlgproc, param))
}

/// # 契約
/// - 拒む: [`dialog_box_indirect_param_a`] の拒むもの
/// - 後: ダイアログとテンプレートの子を Unicode の窓にする他は [`dialog_box_indirect_param_a`] と同じ (PropertySheetW の枠、guest/sheetwide.golden) @test(sake::guests sheetwide::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — テンプレートを読むか、フォントを作った後で止まる
#[flux_rs::spec(fn(&mut Ctx<User>, (Hinstance, Va, Hwnd, Va, Param)) -> Result<Reply, End>)]
pub(super) fn dialog_box_indirect_param_w(ctx: &mut Ctx<'_, '_, User>, (instance, template, owner, dlgproc, param): (Hinstance, Va, Hwnd, Va, Param)) -> Result<Reply, End> {
    let bytes = super::super::menu::resource::readable(ctx, template.get())?;
    open(ctx, "DialogBoxIndirectParamW", (Mode::Modal, Encoding::Wide), &bytes, (instance, owner, dlgproc, param))
}
