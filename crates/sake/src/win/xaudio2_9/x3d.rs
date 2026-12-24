//! xaudio2_9.dll の X3DAudio の関数の表。

use crate::end::End;
use crate::win::Reply;
use crate::win::api::{Api, api};
use crate::win::ctx::Ctx;
use crate::win::x3daudio1_7::X3daudio;
use crate::win::x3daudio1_7::build::Build;
use crate::win::x3daudio1_7::calculate;

/// 実装している xaudio2_9 の X3DAudio の関数。
pub static APIS: [Api; 2] = [
    api!(Xaudio2_9, "X3DAudioInitialize", typed initialize),
    api!(Xaudio2_9, "X3DAudioCalculate", typed calculate),
];

/// X3DAudioInitialize (cdecl) — 話者の配置と音の速さをハンドルに書く。
///
/// # 契約
/// - 拒む: ハンドルに書けなければ access violation
/// - 後: [`calculate::initialize`] の答え @test(sake::guests x3dplace::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ハンドルを書く途中で止まる
pub(in crate::win) fn initialize(ctx: &mut Ctx<'_, '_, X3daudio>, (): ()) -> Result<Reply, End> {
    calculate::initialize(ctx, Build::Sse2)
}

/// X3DAudioCalculate (cdecl) — 聴き手と音源の位置から、頼まれた欄を計算する。
///
/// # 契約
/// - 拒む: [`calculate::calculate`] の拒むもの
/// - 後: [`calculate::calculate`] の答え @test(sake::guests x3dplace::the_default_host_matches_windows) @test(sake::guests x3dscene::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 答えを書く途中で止まる
pub(in crate::win) fn calculate(ctx: &mut Ctx<'_, '_, X3daudio>, (): ()) -> Result<Reply, End> {
    calculate::calculate(ctx, Build::Sse2)
}
