//! VarAdd などの API。

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::ctx::Ctx;
use crate::Oleaut32;
use super::grade::Sum;
use super::{opposite, paired, placed};

/// `VarAdd(左, 右, 答え)`。
///
/// # 契約
/// - 拒む: 測っていない使い方は `Unsupported`、kome の失敗なら `End`
/// - 後: 和。規則はこのファイルの先頭 @test(sake::guests varadd::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, (Va, Va, Va)) -> Result<Reply, End>)]
pub(super) fn var_add(ctx: &mut Ctx<'_, '_, Oleaut32>, places: (Va, Va, Va)) -> Result<Reply, End> {
    paired(ctx, "VarAdd", Sum::Add, places)
}

/// `VarDiv(左, 右, 答え)`。
///
/// # 契約
/// - 拒む: 測っていない使い方は `Unsupported`、kome の失敗なら `End`
/// - 後: 商。規則はこのファイルの先頭 @test(sake::guests vardiv::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, (Va, Va, Va)) -> Result<Reply, End>)]
pub(super) fn var_div(ctx: &mut Ctx<'_, '_, Oleaut32>, places: (Va, Va, Va)) -> Result<Reply, End> {
    paired(ctx, "VarDiv", Sum::Divide, places)
}

/// `VarIdiv(左, 右, 答え)`。
///
/// # 契約
/// - 拒む: 測っていない使い方は `Unsupported`、kome の失敗なら `End`
/// - 後: 整数の商。規則はこのファイルの先頭 @test(sake::guests varidiv::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, (Va, Va, Va)) -> Result<Reply, End>)]
pub(super) fn var_idiv(ctx: &mut Ctx<'_, '_, Oleaut32>, places: (Va, Va, Va)) -> Result<Reply, End> {
    paired(ctx, "VarIdiv", Sum::Whole, places)
}

/// `VarMod(左, 右, 答え)`。
///
/// # 契約
/// - 拒む: 測っていない使い方は `Unsupported`、kome の失敗なら `End`
/// - 後: 整数の商の余り。規則はこのファイルの先頭 @test(sake::guests varmod::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, (Va, Va, Va)) -> Result<Reply, End>)]
pub(super) fn var_mod(ctx: &mut Ctx<'_, '_, Oleaut32>, places: (Va, Va, Va)) -> Result<Reply, End> {
    paired(ctx, "VarMod", Sum::Rest, places)
}

/// `VarMul(左, 右, 答え)`。
///
/// # 契約
/// - 拒む: 測っていない使い方は `Unsupported`、kome の失敗なら `End`
/// - 後: 積。規則はこのファイルの先頭 @test(sake::guests varmul::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, (Va, Va, Va)) -> Result<Reply, End>)]
pub(super) fn var_mul(ctx: &mut Ctx<'_, '_, Oleaut32>, places: (Va, Va, Va)) -> Result<Reply, End> {
    paired(ctx, "VarMul", Sum::Multiply, places)
}

/// `VarSub(左, 右, 答え)`。
///
/// # 契約
/// - 拒む: 測っていない使い方は `Unsupported`、kome の失敗なら `End`
/// - 後: 差。規則はこのファイルの先頭 @test(sake::guests varsub::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, (Va, Va, Va)) -> Result<Reply, End>)]
pub(super) fn var_sub(ctx: &mut Ctx<'_, '_, Oleaut32>, places: (Va, Va, Va)) -> Result<Reply, End> {
    paired(ctx, "VarSub", Sum::Subtract, places)
}

/// `VarNeg(値, 答え)`。
///
/// # 契約
/// - 拒む: 測っていない使い方は `Unsupported`、kome の失敗なら `End`
/// - 後: [`opposite`] @test(sake::guests varkinds::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, (Va, Va)) -> Result<Reply, End>)]
pub(super) fn var_neg(ctx: &mut Ctx<'_, '_, Oleaut32>, (value, to): (Va, Va)) -> Result<Reply, End> {
    let made = opposite(ctx, value.get());
    placed(ctx, to.get(), made)
}
