//! 窓の枠の色 (`DwmGetColorizationColor`)。色と不透明かどうかは CI の Windows の既定の設定で測った値
//! (guest/dwmcolor.golden)。最後のエラーは変えない。

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::abi::{self, Guest};
use sake::win::api::{Api, api};
use sake::win::ctx::Ctx;

use super::Dwmapi;
use super::cases::DwmapiCase;

/// 色の関数。
pub static APIS: [Api; 1] = [
    api!(Dwmapi, "DwmGetColorizationColor", portable get_colorization_color),
];

/// 既定の設定の窓の色 (0xAARRGGBB)。
const COLOR: u32 = 0xe300_6fc4;
/// 既定の設定では不透明に混ぜる (TRUE)。
const OPAQUE_BLEND: u32 = 1;
/// S_OK。
const S_OK: u32 = 0;
/// E_INVALIDARG。
const E_INVALIDARG: u32 = 0x8007_0057;

/// `DwmGetColorizationColor(色, 不透明か)`。
///
/// # 契約
/// - 拒む: 書けない受け取り先は `Unsupported`
/// - 後: どちらかが NULL なら何も書かずに E_INVALIDARG、他は色と TRUE を書いて S_OK @test(sake::guests dwmcolor::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwmapi>, (Va, Va)) -> Result<Reply, End>)]
fn get_colorization_color(ctx: &mut Ctx<'_, '_, Dwmapi>, (color, opaque): (Va, Va)) -> Result<Reply, End> {
    const API: &str = "DwmGetColorizationColor";
    if color.get() == 0 || opaque.get() == 0 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    for (out, value) in [(color, COLOR), (opaque, OPAQUE_BLEND)] {
        abi::write_u32(ctx.process(), ctx.env(), out, value).or_unsupported(API, DwmapiCase::UnwritableReceiver)?;
    }
    Ok(Reply::Return(S_OK))
}
