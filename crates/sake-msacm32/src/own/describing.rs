//! 形式の大きさを読む。

use super::super::Msacm32;
use sake_msacm32_core::format::TAG_PCM;
use sake::end::End;
use sake::win::ctx::Ctx;
use super::*;

/// 元の形式の WAVEFORMATEX のバイト数。
///
/// # 契約
/// - 拒む: 読めなければ `api` の `End`
/// - 後: 種類の番号と、PCM は 16、他は cbSize を足したバイト数 @test(sake::guests acmuser::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる。ゲストの状態は変えない
#[flux_rs::spec(fn(&mut Ctx<Msacm32>, &str, u32) -> Result<(u32, u32), End>)]
pub(super) fn shape(ctx: &mut Ctx<'_, '_, Msacm32>, api: &'static str, at: u32) -> Result<(u32, u32), End> {
    let tag = short(ctx, api, at)?;
    if tag == u32::from(TAG_PCM) {
        return Ok((tag, 16));
    }
    Ok((tag, short(ctx, api, at.wrapping_add(16))?.saturating_add(18)))
}
