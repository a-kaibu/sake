//! 共有モードのクライアント (IAudioClient) と、その出力の面 (IAudioRenderClient)。
//!
//! 流れの数え方は [`super::stream`]、形式の受け入れは [`super::format`]。用意 (Initialize) の前は、形式と周期の問い合わせの他は
//! AUDCLNT_E_NOT_INITIALIZED。

mod render;
pub(super) use self::render::{get_buffer, release_buffer};
mod queries;
pub(super) use self::queries::{get_buffer_size, get_stream_latency, get_current_padding, is_format_supported, get_mix_format, get_device_period};
use sake::win::args::{ComObject, Flags, Offset, ValueType};
use sake_winmm_core::wasapi::Halves;
use sake_winmm_core::wasapi::request::{self, Flagged};
use sake_winmm_core::wasapi::convert;
use sake_winmm_core::wasapi::format::{self, Converted, EXTRA_LEN, Layout, PLAIN_LEN, Shape, Verdict};
use sake_winmm_core::wasapi::stream::{Area, Pace, Stream, frames_for};
use super::pacer::{self, Turn};
use super::{on_table, E_INVALIDARG, E_OUTOFMEMORY, ARITHMETIC_OVERFLOW, E_NOINTERFACE, E_POINTER, Thing, Wanted, advance, make, put, refuse, thing, wanted};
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
use sake::win::{Env, Reply, state};

/// S_FALSE。
const S_FALSE: u32 = 1;
/// AUDCLNT_E_NOT_INITIALIZED。
pub(super) const NOT_INITIALIZED: u32 = 0x8889_0001;
/// AUDCLNT_E_ALREADY_INITIALIZED。
const ALREADY_INITIALIZED: u32 = 0x8889_0002;
/// AUDCLNT_E_WRONG_ENDPOINT_TYPE。
const WRONG_ENDPOINT_TYPE: u32 = 0x8889_0003;
/// AUDCLNT_E_DEVICE_INVALIDATED (二度目の Initialize を断った後の GetStreamLatency)。
const DEVICE_INVALIDATED: u32 = 0x8889_0004;
/// AUDCLNT_E_NOT_STOPPED。
const NOT_STOPPED: u32 = 0x8889_0005;
/// AUDCLNT_E_EVENTHANDLE_NOT_SET。
const HANDLE_NOT_SET: u32 = 0x8889_0014;
/// AUDCLNT_E_BUFFER_TOO_LARGE。
const BUFFER_TOO_LARGE: u32 = 0x8889_0006;
/// AUDCLNT_E_OUT_OF_ORDER。
const OUT_OF_ORDER: u32 = 0x8889_0007;
/// AUDCLNT_E_UNSUPPORTED_FORMAT。
const UNSUPPORTED_FORMAT: u32 = 0x8889_0008;
/// AUDCLNT_E_INVALID_SIZE。
const INVALID_SIZE: u32 = 0x8889_0009;
/// AUDCLNT_E_BUFFER_OPERATION_PENDING。
const OPERATION_PENDING: u32 = 0x8889_000B;
/// AUDCLNT_SHAREMODE_SHARED。
const SHARED: u32 = 0;
/// AUDCLNT_SHAREMODE_EXCLUSIVE。
const EXCLUSIVE: u32 = 1;
/// AUDCLNT_BUFFERFLAGS_SILENT。
const SILENT: u32 = 2;
/// 装置の周期 (100 ナノ秒の数)。
const PERIOD: u64 = 100_000;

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

/// 番地 `addr` の形式。
///
/// # 契約
/// - 拒む: 読めないか、測っていない形の形式なら `api` の `End`
/// - 後: 読んだ欄 @test(sake::guests wasapiclient::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために `Env::mem` で書き換えられる形で借りる。ゲストの状態は変えない
#[flux_rs::spec(fn(&mut Ctx<Winmm>, &str, u32) -> Result<Shape, End>)]
fn read_format(ctx: &mut Ctx<'_, '_, Winmm>, api: &'static str, addr: u32) -> Result<Shape, End> {
    let mut plain = [0u8; PLAIN_LEN];
    abi::read_into(ctx.process(), ctx.env(), Va::new(addr), &mut plain).or_unsupported(api, WinmmCase::UnreadableAudioArgument)?;
    let [.., extra0, extra1] = plain;
    let mut extra = [0u8; 22];
    let extended = u16::from_le_bytes([extra0, extra1]) >= EXTRA_LEN;
    if extended {
        abi::read_into(ctx.process(), ctx.env(), Va::new(addr.wrapping_add(18)), &mut extra).or_unsupported(api, WinmmCase::UnreadableAudioArgument)?;
    }
    Shape::read(&plain, extended.then_some(&extra)).ok_or(unsupported(api, WinmmCase::AudioFormat))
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
    let shape = read_format(ctx, API, format.get())?;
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

/// IAudioClient::Start。
///
/// # 契約
/// - 拒む: クライアントでないポインタなら `End`
/// - 後: 用意していなければ AUDCLNT_E_NOT_INITIALIZED、鳴っていれば AUDCLNT_E_NOT_STOPPED。他は鳴らし始めて S_OK @test(sake::guests wasapirender::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn start(ctx: &mut Ctx<'_, '_, Winmm>, (this,): (ComObject,)) -> Result<Reply, End> {
    let client = client(ctx, "IAudioClient::Start", this.0)?;
    let now = ctx.now();
    catch_up(ctx, client);
    let waiting = ctx.dll().audio.pacers.values().any(|pacer| pacer.serves(client));
    let answer = match current(ctx, client) {
        None => NOT_INITIALIZED,
        Some(stream) if stream.evented && !waiting => HANDLE_NOT_SET,
        Some(stream) => if stream.start(now) { S_OK } else { NOT_STOPPED },
    };
    if answer == S_OK {
        pacer::turn(ctx, client, Turn::Start)?;
    }
    Ok(Reply::Return(answer))
}

/// IAudioClient::Stop。
///
/// # 契約
/// - 拒む: クライアントでないポインタなら `End`
/// - 後: 用意していなければ AUDCLNT_E_NOT_INITIALIZED、止まっていれば S_FALSE。他は溜まりを残して止めて S_OK @test(sake::guests wasapirender::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn stop(ctx: &mut Ctx<'_, '_, Winmm>, (this,): (ComObject,)) -> Result<Reply, End> {
    let client = client(ctx, "IAudioClient::Stop", this.0)?;
    catch_up(ctx, client);
    let answer = match current(ctx, client) {
        None => NOT_INITIALIZED,
        Some(stream) => if stream.stop() { S_OK } else { S_FALSE },
    };
    if answer == S_OK {
        pacer::turn(ctx, client, Turn::Stop)?;
    }
    Ok(Reply::Return(answer))
}

/// IAudioClient::Reset。
///
/// # 契約
/// - 拒む: クライアントでないポインタなら `End`
/// - 後: 用意していなければ AUDCLNT_E_NOT_INITIALIZED、鳴っていれば AUDCLNT_E_NOT_STOPPED、区画を貸してあれば AUDCLNT_E_BUFFER_OPERATION_PENDING (プロセスで初めなら最後のエラーは 0)。他は溜まりを捨てて S_OK @test(sake::guests wasapirender::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn reset(ctx: &mut Ctx<'_, '_, Winmm>, (this,): (ComObject,)) -> Result<Reply, End> {
    let client = client(ctx, "IAudioClient::Reset", this.0)?;
    catch_up(ctx, client);
    Ok(Reply::Return(match current(ctx, client) {
        None => NOT_INITIALIZED,
        Some(stream) if stream.is_running() => NOT_STOPPED,
        Some(stream) if stream.is_lent() => {
            if !core::mem::replace(&mut ctx.dll_mut().audio.pending, true) {
                ctx.set_last_error(WinError::SUCCESS)?;
            }
            OPERATION_PENDING
        }
        Some(stream) => {
            stream.clear();
            S_OK
        }
    }))
}

/// IAudioClient::GetService。
///
/// # 契約
/// - 拒む: クライアントでないポインタ、測っていない IID、書けない出力先なら `End`
/// - 後: 出力先が NULL なら E_POINTER。用意していなければ NULL を書いて AUDCLNT_E_NOT_INITIALIZED。IAudioRenderClient なら、生きている間は同じ出力の面を書いて参照を増やし S_OK。IAudioCaptureClient は AUDCLNT_E_WRONG_ENDPOINT_TYPE、IUnknown と IAudioClient は E_NOINTERFACE で、NULL を書く @test(sake::guests wasapiclient::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, (ComObject, Va, Va)) -> Result<Reply, End>)]
pub(super) fn get_service(ctx: &mut Ctx<'_, '_, Winmm>, (this, iid, out): (ComObject, Va, Va)) -> Result<Reply, End> {
    const API: &str = "IAudioClient::GetService";
    let client = client(ctx, API, this.0)?;
    if out.get() == 0 {
        return Ok(Reply::Return(E_POINTER));
    }
    catch_up(ctx, client);
    let Some(stream) = current(ctx, client) else { return refuse(ctx, API, out.get(), NOT_INITIALIZED) };
    let held = stream.render;
    match wanted(ctx, API, iid.get())? {
        Wanted::Render => {}
        Wanted::Capture => return refuse(ctx, API, out.get(), WRONG_ENDPOINT_TYPE),
        Wanted::Unknown | Wanted::Client => return refuse(ctx, API, out.get(), E_NOINTERFACE),
        Wanted::Enumerator | Wanted::Collection | Wanted::Device | Wanted::Endpoint | Wanted::Store => {
            return Err(unsupported(API, WinmmCase::AudioInterface));
        }
    }
    let render = if let Some(render) = held {
        on_table("IAudioClient::GetService", ctx.dll_mut().audio.things.add(render))?;
        render
    } else {
        let render = make(ctx, Thing::Render(client))?;
        let audio = &mut ctx.dll_mut().audio;
        on_table("IAudioClient::GetService", audio.things.add(client))?;
        audio.streams.get_mut(&client).ok_or(state("用意した流れが無い"))?.render = Some(render);
        render
    };
    put(ctx, API, out.get(), &render.to_le_bytes())?;
    Ok(Reply::Return(S_OK))
}
