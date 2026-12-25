//! `addr` の WAVEFORMATEX の読み取り。形式の計算は `sake_msacm32_core::format`。

use sake::end::End;
use sake::guest::Va;
use sake::win::env::abi::{self, Guest};
use sake::win::api::unsupported;
use crate::cases::Msacm32Case;
use sake::win::ctx::Ctx;
use sake_msacm32_core::format::{Fields, Format, Head};

/// `addr` の WAVEFORMATEX を読む。
///
/// # 契約
/// - 拒む: 読めない形式か、[`super::driver::known`] の他の駆動部の形式なら `End`
/// - 後: 標準の形式。IMA と Microsoft の平均のバイト数はどの値でもよい。他の欄が合わないか、どの駆動部も知らない形式なら `None` @test(sake::guests acmstream::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる。ゲストの状態は変えない
///
/// 篩型で絞らない: 番地はどの値でも (読めなければ拒む)
#[flux_rs::spec(fn(&mut Ctx<super::Msacm32>, &str, u32) -> Result<Option<Format>, End>)]
pub(super) fn read(ctx: &mut Ctx<'_, '_, super::Msacm32>, api: &'static str, addr: u32) -> Result<Option<Format>, End> {
    let words: [u32; 4] = abi::read_value(ctx.process(), ctx.env(), Va::new(addr)).or_unsupported(api, Msacm32Case::UnreadableArgs)?;
    let extended = match Head::new(Fields::new(words)) {
        Head::Pcm(format) => return Ok(format),
        Head::Other(tag) if super::driver::every().iter().any(|(_, driver)| driver.handles(tag)) => return Err(unsupported(api, Msacm32Case::OtherCodec)),
        Head::Unfit | Head::Other(_) => return Ok(None),
        Head::Adpcm(extended) => extended,
    };
    let got = abi::read_vec(ctx.process(), ctx.env(), Va::new(addr.wrapping_add(16)), extended.extra_len()).or_unsupported(api, Msacm32Case::UnreadableArgs)?;
    Ok(extended.check(&got))
}
