//! 音量計が受ける形式の問い合わせ。

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::unsupported;
use sake::win::args::ComObject;
use sake::win::ctx::Ctx;
use sake_xaudio2_core::meter::{Asked, Extended, Other, Support, supports};
use super::super::S_OK;
use super::super::cases::Xaudio2Case;
use super::super::making::extension_at;
use super::super::state::Xaudio2;
use super::*;

/// XAPO_E_FORMAT_UNSUPPORTED。
pub(super) const UNSUPPORTED_FORMAT: u32 = 0x8897_0001;

/// 番地の WAVEFORMATEX (拡張形式なら後ろの欄も)。
#[flux_rs::spec(fn(&mut Ctx<Xaudio2>, Va) -> Result<Result<Asked, Reply>, End>)]
pub(super) fn asked_at(ctx: &mut Ctx<'_, '_, Xaudio2>, at: Va) -> Result<Result<Asked, Reply>, End> {
    let [t0, t1, c0, c1, r0, r1, r2, r3, a0, a1, a2, a3, l0, l1, b0, b1] = match ctx.read_or_raise::<[u8; 16]>(at)? {
        Ok(bytes) => bytes,
        Err(reply) => return Ok(Err(reply)),
    };
    let mut asked = Asked {
        tag: u16::from_le_bytes([t0, t1]),
        channels: u16::from_le_bytes([c0, c1]),
        rate: u32::from_le_bytes([r0, r1, r2, r3]),
        average: u32::from_le_bytes([a0, a1, a2, a3]),
        align: u16::from_le_bytes([l0, l1]),
        bits: u16::from_le_bytes([b0, b1]),
        extended: None,
    };
    if asked.tag == sake_xaudio2_core::format::EXTENSIBLE {
        let ([x0, x1, _, _, m0, m1, m2, m3], subtype) = match extension_at(ctx, at)? {
            Ok(extension) => extension,
            Err(reply) => return Ok(Err(reply)),
        };
        asked.extended = Some(Extended { extra: u16::from_le_bytes([x0, x1]), mask: u32::from_le_bytes([m0, m1, m2, m3]), subtype });
    }
    Ok(Ok(asked))
}

/// IsInputFormatSupported。
#[flux_rs::spec(fn(&mut Ctx<Xaudio2>, (ComObject, Va, Va, Va)) -> Result<Reply, End>)]
pub(crate) fn is_input_format_supported(ctx: &mut Ctx<'_, '_, Xaudio2>, (this, other, asked, near): (ComObject, Va, Va, Va)) -> Result<Reply, End> {
    format_supported(ctx, "VolumeMeter::IsInputFormatSupported", (this.0, other, asked, near))
}

/// IsOutputFormatSupported。
#[flux_rs::spec(fn(&mut Ctx<Xaudio2>, (ComObject, Va, Va, Va)) -> Result<Reply, End>)]
pub(crate) fn is_output_format_supported(ctx: &mut Ctx<'_, '_, Xaudio2>, (this, other, asked, near): (ComObject, Va, Va, Va)) -> Result<Reply, End> {
    format_supported(ctx, "VolumeMeter::IsOutputFormatSupported", (this.0, other, asked, near))
}

/// 形式を受けるか。受けなければ、`near` に番地があれば近い形式をプロセスのヒープに書く。
#[flux_rs::spec(fn(&mut Ctx<Xaudio2>, &str, (u32, Va, Va, Va)) -> Result<Reply, End>)]
pub(super) fn format_supported(ctx: &mut Ctx<'_, '_, Xaudio2>, api: &'static str, (this, other, asked, near): (u32, Va, Va, Va)) -> Result<Reply, End> {
    owner(ctx, this)?;
    let other = match asked_at(ctx, other)? {
        Ok(other) => Other { channels: other.channels, rate: other.rate },
        Err(reply) => return Ok(reply),
    };
    let asked = match asked_at(ctx, asked)? {
        Ok(asked) => asked,
        Err(reply) => return Ok(reply),
    };
    match supports(asked, other) {
        Support::Supported => Ok(Reply::Return(S_OK)),
        Support::Invalid => Ok(Reply::Return(E_INVALIDARG)),
        Support::Unmeasured => Err(unsupported(api, Xaudio2Case::MeterFormat)),
        Support::Nearest(bytes) => {
            if near.get() == 0 {
                return Ok(Reply::Return(UNSUPPORTED_FORMAT));
            }
            hand_out(ctx, &bytes, near, UNSUPPORTED_FORMAT)
        }
    }
}
