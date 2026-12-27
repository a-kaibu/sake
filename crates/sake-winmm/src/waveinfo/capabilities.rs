//! waveOut の装置の能力を書く。

use sake::end::End;
use sake::guest::{Va, host_len};
use sake::win::Reply;
use sake::win::abi::{self, Guest};
use sake::win::api::unsupported;
use sake::win::args::{DataLength, WaveOut};
use crate::cases::WinmmCase;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake_kernel32::folders::Chars;
use super::super::Winmm;
use super::super::api::{read_words, write_word};
use super::*;

/// 説明の関数 `api` の処理。
///
/// # 契約
/// - 拒む: 構造体より大きい大きさ (Windows は後ろにも何かを書く) と、書けない入れ物は `Unsupported`
/// - 後: 大きさ 0 は MMSYSERR_NOERROR、NULL は MMSYSERR_INVALPARAM (どちらも最後のエラーを変えない)。無い装置は MMSYSERR_BADDEVICEID で、W 版だけが最後のエラーを 0 にする。他は説明を写して MMSYSERR_NOERROR、W 版の小さい大きさは仮想の装置の dwSupport の位置に旗を足すだけで MMSYSERR_INVALPARAM。どちらも最後のエラーは、開いている装置があれば ERROR_SXS_KEY_NOT_FOUND、無ければ 0 @test(sake::guests waveinfo::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, &str, Chars, (WaveOut, Va, DataLength)) -> Result<Reply, End>)]
pub(super) fn dev_caps(ctx: &mut Ctx<'_, '_, Winmm>, api: &'static str, chars: Chars, (device, caps, size): (WaveOut, Va, DataLength)) -> Result<Reply, End> {
    let wish = Wish::of(chars, size.0, caps.get());
    match wish {
        Wish::Nothing => return Ok(Reply::Return(MMSYSERR_NOERROR)),
        Wish::NoRoom => return Ok(Reply::Return(MMSYSERR_INVALPARAM)),
        Wish::Copy(_) | Wish::Short | Wish::Long => {}
    }
    let Some(named) = named(ctx, device.0) else {
        return match chars {
            Chars::Ansi => Ok(Reply::Return(MMSYSERR_BADDEVICEID)),
            Chars::Wide => ctx.fail(WinError::SUCCESS, MMSYSERR_BADDEVICEID),
        };
    };
    let (winmm, core, env) = ctx.parts();
    let error = if winmm.any_open() { WinError::SXS_KEY_NOT_FOUND } else { WinError::SUCCESS };
    let (written, answer) = match wish {
        Wish::Copy(keep) => {
            let mut bytes = caps_of(named.route()).bytes(chars);
            bytes.truncate(host_len(keep));
            (abi::write_bytes(core.process, env, caps, &bytes).or_none()?.is_some(), MMSYSERR_NOERROR)
        }
        Wish::Short => (named.route() == Route::Mapper || flag_support(core.process, env, caps.get())?, MMSYSERR_INVALPARAM),
        Wish::Nothing | Wish::NoRoom | Wish::Long => return Err(unsupported(api, WinmmCase::LongWaveCaps)),
    };
    if !written {
        return Err(unsupported(api, WinmmCase::UnwritableWaveCaps));
    }
    ctx.fail(error, answer)
}

/// 写さない WAVEOUTCAPSW の dwSupport の位置に、仮想の装置の旗を足す。書けなければ `false`。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: 読み書きできれば、元の語と旗の和を書いて `true` @test(sake::guests waveinfo::the_default_host_matches_windows)
#[flux_rs::spec(fn(kome::ProcessId, &mut sake::win::Env, u32) -> Result<bool, End>)]
pub(super) fn flag_support(process: kome::ProcessId, env: &mut sake::win::Env<'_>, caps: u32) -> Result<bool, End> {
    let Some(at) = caps.checked_add(WIDE_SUPPORT_AT) else { return Ok(false) };
    match read_words::<1>(process, env, at)? {
        Some([support]) => write_word(process, env, at, support | SUPPORT),
        None => Ok(false),
    }
}

/// # 契約
/// - 拒む: [`dev_caps`] の拒むもの
/// - 後: [`dev_caps`] の WAVEOUTCAPSA @test(sake::guests waveinfo::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, (WaveOut, Va, DataLength)) -> Result<Reply, End>)]
pub(super) fn wave_out_get_dev_caps_a(ctx: &mut Ctx<'_, '_, Winmm>, args: (WaveOut, Va, DataLength)) -> Result<Reply, End> {
    dev_caps(ctx, "waveOutGetDevCapsA", Chars::Ansi, args)
}

/// # 契約
/// - 拒む: [`dev_caps`] の拒むもの
/// - 後: [`dev_caps`] の WAVEOUTCAPSW @test(sake::guests waveinfo::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, (WaveOut, Va, DataLength)) -> Result<Reply, End>)]
pub(super) fn wave_out_get_dev_caps_w(ctx: &mut Ctx<'_, '_, Winmm>, args: (WaveOut, Va, DataLength)) -> Result<Reply, End> {
    dev_caps(ctx, "waveOutGetDevCapsW", Chars::Wide, args)
}
