//! ゲストのメモリから音の形式を読む。形式の規則は [`sake_dsound_core::wave`]。

pub(super) use sake_dsound_core::wave::{Verdict, Wave, verdict};

use super::Dsound;
use super::api::dread;
use sake::end::End;
use sake::win::api::unsupported;
use sake::win::ctx::Ctx;

use crate::cases::DsoundCase;

/// WAVEFORMATEX のバイト数。
const HEAD: u32 = 18;

/// ゲストの番地 `at` の形式を読む。
///
/// # 契約
/// - 拒む: 読めなければ `End`
/// - 後: 形式の番号が PCM なら WAVEFORMATEX の 18 バイト (cbSize は 0)、他は cbSize の数だけの続きまで @test(sake::guests dsformat::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる。ゲストの状態は変えない
#[flux_rs::spec(fn(&mut Ctx<Dsound>, &str, u32) -> Result<Wave, End>)]
pub(super) fn read(ctx: &mut Ctx<'_, '_, Dsound>, api: &'static str, at: u32) -> Result<Wave, End> {
    let bytes = dread(ctx, api, at, HEAD)?;
    let head: &[u8; 18] = bytes.first_chunk().ok_or(unsupported(api, DsoundCase::UnreadableArgs))?;
    let extension = dread(ctx, api, at.wrapping_add(HEAD), u32::from(Wave::extension_len(head)))?;
    Ok(Wave::parse(head, extension.into_boxed_slice()))
}
