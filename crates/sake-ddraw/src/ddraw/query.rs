//! DirectDraw の照会 — GetCaps・GetDisplayMode・GetFourCCCodes。どの版からも同じ関数を使い、記述の形と渡す面の版だけが違う。
//!
//! 実機の測定: GetCaps は DDCAPS の大きさが 0x13c・0x16c・0x17c のときだけ成功し、NULL や
//! 大きさ欄の合わない構造は E_INVALIDARG (ddcaps.golden)。能力の値は参照機の答えを写す。
//! GetDisplayMode は参照機の表示 (2560×1440・32bpp) を答える。GetFourCCCodes は DD_OK で個数を変えない。


use sake::guest::Va;
use sake::win::args::Hdc;
use super::api::{DD_OK, DDERR_NOTFOUND, E_INVALIDARG, device, device_mut, surface, write_out};
use super::faces::SurfaceVersion;
use super::refs::{lend, surface_face};
use sake::end::End;
use sake::win::ctx::Ctx;
use crate::ddraw::Ddraw;
use sake::win::Reply;

/// ddraw.dll の関数 GetSurfaceFromDC: DC の面と、面の DirectDraw の表示の装置の DC。
///
/// # 契約
/// - 拒む: 書けない出力先なら `End`。オブジェクトが尽きれば `Limit`
/// - 後: `out` が NULL なら E_INVALIDARG、`device_dc` が NULL なら面へ NULL を書いて E_INVALIDARG、GetDC の DC でなければ両方へ NULL を書いて DDERR_NOTFOUND。
///   ほかは IDirectDrawSurface に参照を一つ足して書き、画面の DC を書いて DD_OK @test(sake::guests ddrefs::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 参照を増やした後で書けずに止まる
/// - 順序: 画面の DC を用意してから面を渡す
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (Hdc, Va, Va)) -> Result<Reply, End>)]
pub(super) fn surface_from_dc(ctx: &mut Ctx<'_, '_, Ddraw>, (hdc, out, device_dc): (Hdc, Va, Va)) -> Result<Reply, End> {
    const API: &str = "GetSurfaceFromDC";
    if out.get() == 0 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    if device_dc.get() == 0 {
        write_out(ctx, API, out.get(), &[0; 4])?;
        return Ok(Reply::Return(E_INVALIDARG));
    }
    let Some(core) = ctx.dll().table.surface_of_dc(hdc.0) else {
        write_out(ctx, API, out.get(), &[0; 4])?;
        write_out(ctx, API, device_dc.get(), &[0; 4])?;
        return Ok(Reply::Return(DDERR_NOTFOUND));
    };
    let maker = surface(ctx.dll(), API, core)?.owner.face;
    let known = device(ctx.dll(), API, maker)?.screen_dc;
    let screen = match known {
        Some(screen) => screen,
        None => super::needs::screen_dc(ctx)?.0,
    };
    device_mut(ctx.dll_mut(), API, maker)?.screen_dc = Some(screen);
    let face = surface_face(ctx, API, core, SurfaceVersion::First)?;
    lend(ctx, API, out.get(), face)?;
    write_out(ctx, API, device_dc.get(), &screen.to_le_bytes())?;
    Ok(Reply::Return(DD_OK))
}
