//! mpr の関数。

use sake_save::Save;

use sake::win::api::{Api, api};
use sake::win::ctx::Ctx;
use sake_mpr_core::universal;
use sake_winapi::guest::Guest;

/// mpr の状態 (プロセスごと。`sake_windows::leaves` が持つ)。mpr の関数は自分の状態を持たず、触れるのはプロセスの核と
/// 他の DLL への口 (`needs.rs`) だけであることを、空の型で表す。
#[derive(Debug, Default, Save)]
pub struct Mpr;

sake::win::leaf::leaf!(Mpr, Mpr);

/// この DLL の関数の表。
static TABLES: &[&[Api]] = &[&APIS];

/// 網の名前の関数。
static APIS: [Api; 2] = [
    api!(Mpr, "WNetGetUniversalNameA", pure(bare) universal::universal_name_a),
    api!(Mpr, "WNetGetUniversalNameW", pure(bare) universal::universal_name_w),
];

/// ゲストのメモリだけ。
fn bare<'a>(ctx: &'a mut Ctx<'_, '_, Mpr>) -> Guest<'a> {
    let process = ctx.process();
    Guest::new(ctx.env(), process)
}

impl sake::win::ctx::SetsLastError for Mpr {}
