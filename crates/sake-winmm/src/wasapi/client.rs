//! 共有モードのクライアント (IAudioClient) と、その出力の面 (IAudioRenderClient)。
//!
//! 流れの数え方は [`super::stream`]、形式の受け入れは [`super::format`]。用意 (Initialize) の前は、形式と周期の問い合わせの他は
//! AUDCLNT_E_NOT_INITIALIZED。

use sake::win::args::{ComObject, Flags, Offset, ValueType};
use sake_winmm_core::wasapi::Halves;
use sake_winmm_core::wasapi::calls::formats;
pub(super) use sake_winmm_core::wasapi::calls::streaming::NOT_INITIALIZED;
use sake_winmm_core::wasapi::request::{self, Flagged};
use sake_winmm_core::wasapi::convert;
use sake_winmm_core::wasapi::format::{self, Converted, Layout, Verdict};
use sake_winmm_core::wasapi::stream::{Area, Pace, Stream, frames_for};
use super::{on_table, E_INVALIDARG, E_OUTOFMEMORY, ARITHMETIC_OVERFLOW, E_POINTER, Thing, advance, thing};
use sake::end::End;
use sake::guest::Va;
use sake::host::{Output, Sound, SoundFormat, SoundSample, SoundStream};
use sake::win::abi::{self, Guest};
use sake::win::api::unsupported;
use crate::cases::WinmmCase;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::ole32::com::S_OK;
use crate::{Winmm, needs};
use sake::win::{Env, Reply};

/// AUDCLNT_E_ALREADY_INITIALIZED。
const ALREADY_INITIALIZED: u32 = 0x8889_0002;
/// AUDCLNT_E_UNSUPPORTED_FORMAT。
const UNSUPPORTED_FORMAT: u32 = 0x8889_0008;
/// AUDCLNT_SHAREMODE_EXCLUSIVE。
const EXCLUSIVE: u32 = 1;

/// クライアント `this` の主なポインタ。
///
/// # 契約
/// - 拒む: クライアントでなければ `api` の `End`
/// - 後: 主なポインタ @test(sake::guests wasapiclient::the_default_host_matches_windows)
pub(super) fn client(ctx: &Ctx<'_, '_, Winmm>, api: &'static str, this: u32) -> Result<u32, End> {
    match thing(ctx, api, this)? {
        (main, Thing::Client) => Ok(main),
        _ => Err(unsupported(api, WinmmCase::AudioNotObject)),
    }
}

/// クライアント `client` の用意した流れの装置を、今まで進める。
///
/// # 契約
/// - 後: 用意した流れがあれば、過ぎた分のフレームをホストへ渡した流れ @test(sake::guests wasapirender::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, u32))]
fn catch_up(ctx: &mut Ctx<'_, '_, Winmm>, client: u32) {
    let (winmm, _, env): (&mut Winmm, _, &mut Env<'_>) = ctx.parts();
    if let Some(stream) = winmm.audio.streams.get_mut(&client) {
        advance(stream, env, client);
    }
}

/// クライアント `client` の用意した流れ。
///
/// # 契約
/// - 拒む: 用意していなければ `None`
/// - 後: 用意した流れ @test(sake::guests wasapirender::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, u32) -> Option<&mut Stream>)]
fn current<'c>(ctx: &'c mut Ctx<'_, '_, Winmm>, client: u32) -> Option<&'c mut Stream> {
    ctx.dll_mut().audio.streams.get_mut(&client)
}

/// IAudioClient::Initialize。
///
/// # 契約
/// - 拒む: クライアントでないポインタ、排他モード、測っていない旗・周期、10 秒より長い区画、読めないセッション、測っていない形式なら `End`
/// - 後: 用意してあれば AUDCLNT_E_ALREADY_INITIALIZED。知らないモードと欄の食い違う形式は E_INVALIDARG、NULL の形式は E_POINTER、測った知らない旗は AUDCLNT_E_INVALID_STREAM_FLAG か E_INVALIDARG、負の長さは E_INVALIDARG、混ぜる形式と違う周波数かチャンネルの数は、AUTOCONVERTPCM が無ければ AUDCLNT_E_UNSUPPORTED_FORMAT で、あれば変換する流れ。他は区画を確保して S_OK で、プロセスで初めの用意なら最後のエラーは 0 @test(sake::guests wasapiflags::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, (ComObject, ValueType, Flags, Offset, Offset, Offset, Offset, Va, Va)) -> Result<Reply, End>)]
pub(super) fn initialize(ctx: &mut Ctx<'_, '_, Winmm>, (this, mode, flags, length_low, length_high, _, _, format, session): (ComObject, ValueType, Flags, Offset, Offset, Offset, Offset, Va, Va)) -> Result<Reply, End> {
    const API: &str = "IAudioClient::Initialize";
    let client = client(ctx, API, this.0)?;
    catch_up(ctx, client);
    if let Some(stream) = current(ctx, client) {
        stream.refused_again = true;
        return Ok(Reply::Return(ALREADY_INITIALIZED));
    }
    match (mode.0, format.get()) {
        (EXCLUSIVE, _) => return Err(unsupported(API, WinmmCase::AudioExclusive)),
        (2.., _) => return Ok(Reply::Return(E_INVALIDARG)),
        (_, 0) => return Ok(Reply::Return(E_POINTER)),
        _ => {}
    }
    let (evented, converting) = match request::flags(flags.0) {
        Flagged::Accepted { evented, converting } => (evented, converting),
        Flagged::Refused(code) => return Ok(Reply::Return(code)),
        Flagged::Unmeasured => return Err(unsupported(API, WinmmCase::AudioInitialize)),
    };
    if session.get() != 0 {
        let mut id = [0u8; 16];
        abi::read_into(ctx.process(), ctx.env(), session, &mut id).or_unsupported(API, WinmmCase::UnreadableAudioArgument)?;
    }
    let process = ctx.process();
    let shape = on_table(API, formats::read_format(&mut sake::win::step::Guest::new(ctx.env(), process), format))?;
    let (layout, pace) = if let Some(quality) = converting {
        match shape.converted() {
            Converted::Accepted { layout, rate } => (layout, Pace::Converting { rate, quality, periods: 0 }),
            Converted::Refused(code) => return Ok(Reply::Return(code)),
            Converted::Unmeasured => return Err(unsupported(API, WinmmCase::AudioFormat)),
        }
    } else {
        match shape.verdict().map_err(|_| unsupported(API, WinmmCase::AudioFormat))? {
            Verdict::Accepted(sample) => (Layout::mixed(sample), Pace::Device),
            Verdict::Different => return Ok(Reply::Return(UNSUPPORTED_FORMAT)),
            Verdict::Broken => return Ok(Reply::Return(E_INVALIDARG)),
        }
    };
    let length = Halves { low: length_low.0, high: length_high.0 }.joined();
    if request::negative(length) {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    let (rate, frames) = match pace {
        Pace::Device => (format::RATE, frames_for(length)),
        Pace::Converting { rate, quality, .. } => (rate, convert::frames(length, rate, quality).ok_or(unsupported(API, WinmmCase::AudioInitialize))?),
    };
    // バイト数が 32 ビットに収まらない区画は、掛け算の溢れの番号で断る (guest/wasapiflags.golden)。
    let Some((frames, bytes)) = u32::try_from(frames).ok().and_then(|frames| Some((frames, layout.bytes(frames)?))) else {
        return Ok(Reply::Return(ARITHMETIC_OVERFLOW));
    };
    let Some(base) = needs::allocate_sound(ctx, bytes)? else { return Ok(Reply::Return(E_OUTOFMEMORY)) };
    let (winmm, _, env) = ctx.parts();
    let mut stream = Stream::new(layout, Area { frames, base: base.get() });
    stream.evented = evented;
    stream.pace = pace;
    winmm.audio.streams.insert(client, stream);
    let format = SoundFormat { rate, channels: layout.channels, sample: SoundSample::Signed16 };
    env.outputs.push(Output::Sound(Sound::Open { stream: SoundStream(client), format }));
    if !core::mem::replace(&mut winmm.audio.prepared, true) {
        ctx.set_last_error(WinError::SUCCESS)?;
    }
    Ok(Reply::Return(S_OK))
}
