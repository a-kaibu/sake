//! 共有モードのクライアント (IAudioClient) と、その出力の面 (IAudioRenderClient)。
//!
//! 流れの数え方は [`super::stream`]、形式の受け入れは [`super::format`]。用意 (Initialize) の前は、形式と周期の問い合わせの他は
//! AUDCLNT_E_NOT_INITIALIZED。

use crate::win::args::{ComObject, DataLength, Flags, Offset, ValueType};
use crate::win::handles::Handle as KernelHandle;
use super::format::{EXTRA_LEN, PLAIN_LEN, Shape, Verdict, mix};
use super::stream::{Lent, Returned, Stream, frames_for};
use super::{E_INVALIDARG, E_NOINTERFACE, E_POINTER, Thing, Wanted, advance, make, put, refuse, thing, wanted};
use crate::end::End;
use crate::guest::Va;
use crate::host::{Output, Sound, SoundFormat, SoundSample, SoundStream};
use crate::win::abi::{self, Guest};
use crate::win::api::unsupported;
use crate::win::cases::WinmmCase;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::ole32::com::S_OK;
use crate::win::winmm::{Winmm, needs};
use crate::win::{Env, Reply, state};

/// S_FALSE。
const S_FALSE: u32 = 1;
/// AUDCLNT_E_NOT_INITIALIZED。
const NOT_INITIALIZED: u32 = 0x8889_0001;
/// AUDCLNT_E_ALREADY_INITIALIZED。
const ALREADY_INITIALIZED: u32 = 0x8889_0002;
/// AUDCLNT_E_WRONG_ENDPOINT_TYPE。
const WRONG_ENDPOINT_TYPE: u32 = 0x8889_0003;
/// AUDCLNT_E_DEVICE_INVALIDATED (二度目の Initialize を断った後の GetStreamLatency)。
const DEVICE_INVALIDATED: u32 = 0x8889_0004;
/// AUDCLNT_E_NOT_STOPPED。
const NOT_STOPPED: u32 = 0x8889_0005;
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
/// AUDCLNT_E_INVALID_STREAM_FLAG。
const INVALID_STREAM_FLAG: u32 = 0x8889_0021;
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
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
fn client(ctx: &Ctx<'_, '_, Winmm>, api: &'static str, this: u32) -> Result<u32, End> {
    match thing(ctx, api, this)? {
        (main, Thing::Client) => Ok(main),
        _ => Err(unsupported(api, WinmmCase::AudioNotObject)),
    }
}

/// クライアント `client` の用意した流れの装置を、今まで進める。
///
/// # 契約
/// - 後: 用意した流れがあれば、過ぎた分のフレームをホストへ渡した流れ @test(sake::guests wasapirender::the_default_host_matches_windows)
/// - 変える: ctx
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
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
/// - 変える: ctx
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, u32) -> Option<&mut Stream>)]
fn current<'c>(ctx: &'c mut Ctx<'_, '_, Winmm>, client: u32) -> Option<&'c mut Stream> {
    ctx.dll_mut().audio.streams.get_mut(&client)
}

/// 番地 `addr` の形式。
///
/// # 契約
/// - 拒む: 読めないか、測っていない形の形式なら `api` の `End`
/// - 後: 読んだ欄 @test(sake::guests wasapiclient::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために `Env::mem` で書き換えられる形で借りる。ゲストの状態は変えない
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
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
/// - 拒む: クライアントでないポインタ、排他モード、測っていない旗・NULL でないセッション・3 秒より長い区画・形式なら `End`
/// - 後: 用意してあれば AUDCLNT_E_ALREADY_INITIALIZED。知らないモードと欄の食い違う形式は E_INVALIDARG、NULL の形式は E_POINTER、知らない旗は AUDCLNT_E_INVALID_STREAM_FLAG、混ぜる形式と違う周波数かチャンネルの数は AUDCLNT_E_UNSUPPORTED_FORMAT。他は区画を確保して S_OK で、プロセスで初めの用意なら最後のエラーは 0 @test(sake::guests wasapiclient::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 区画を確保する途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, (ComObject, ValueType, Flags, Offset, Offset, Offset, Offset, Va, Va)) -> Result<Reply, End>)]
pub(super) fn initialize(ctx: &mut Ctx<'_, '_, Winmm>, (this, mode, flags, length_low, length_high, period_low, period_high, format, session): (ComObject, ValueType, Flags, Offset, Offset, Offset, Offset, Va, Va)) -> Result<Reply, End> {
    const API: &str = "IAudioClient::Initialize";
    let client = client(ctx, API, this.0)?;
    catch_up(ctx, client);
    if let Some(stream) = current(ctx, client) {
        stream.refused_again = true;
        return Ok(Reply::Return(ALREADY_INITIALIZED));
    }
    let period = u64::from(period_low.0) | (u64::from(period_high.0) << 32);
    match (mode.0, format.get(), flags.0) {
        (EXCLUSIVE, _, _) => return Err(unsupported(API, WinmmCase::AudioExclusive)),
        (2.., _, _) => return Ok(Reply::Return(E_INVALIDARG)),
        (_, 0, _) => return Ok(Reply::Return(E_POINTER)),
        (_, _, 1) => return Ok(Reply::Return(INVALID_STREAM_FLAG)),
        (_, _, 0) if session.get() == 0 && matches!(period, 0 | PERIOD) => {}
        _ => return Err(unsupported(API, WinmmCase::AudioInitialize)),
    }
    let sample = match read_format(ctx, API, format.get())?.verdict().map_err(|case| unsupported(API, case))? {
        Verdict::Accepted(sample) => sample,
        Verdict::Different => return Ok(Reply::Return(UNSUPPORTED_FORMAT)),
        Verdict::Broken => return Ok(Reply::Return(E_INVALIDARG)),
    };
    let length = u64::from(length_low.0) | (u64::from(length_high.0) << 32);
    let frames = frames_for(length).ok_or(unsupported(API, WinmmCase::AudioInitialize))?;
    let bytes = frames.checked_mul(sample.frame()).ok_or(state("音の区画の大きさ"))?;
    let base = needs::allocate_sound(ctx, bytes)?;
    let (winmm, _, env) = ctx.parts();
    winmm.audio.streams.insert(client, Stream::new(sample, frames, base));
    let format = SoundFormat { rate: super::format::RATE, channels: super::format::CHANNELS, sample: SoundSample::Signed16 };
    env.outputs.push(Output::Sound(Sound::Open { stream: SoundStream(client), format }));
    if !core::mem::replace(&mut winmm.audio.prepared, true) {
        ctx.set_last_error(WinError::SUCCESS)?;
    }
    Ok(Reply::Return(S_OK))
}

/// 用意した流れの値 `value` を `out` へ書く。
///
/// # 契約
/// - 拒む: クライアントでないポインタ、書けない出力先なら `End`
/// - 後: 用意していなければ AUDCLNT_E_NOT_INITIALIZED、出力先が NULL なら E_POINTER、`value` の失敗はその答え。他は値を書いて S_OK @test(sake::guests wasapiclient::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn<F>(&mut Ctx<Winmm>, &str, (ComObject, Va), F) -> Result<Reply, End>)]
fn told<F: Fn(&Stream) -> Result<Vec<u8>, u32>>(ctx: &mut Ctx<'_, '_, Winmm>, api: &'static str, (this, out): (ComObject, Va), value: F) -> Result<Reply, End> {
    let client = client(ctx, api, this.0)?;
    catch_up(ctx, client);
    let Some(stream) = current(ctx, client) else { return Ok(Reply::Return(NOT_INITIALIZED)) };
    if out.get() == 0 {
        return Ok(Reply::Return(E_POINTER));
    }
    match value(stream) {
        Ok(bytes) => {
            put(ctx, api, out.get(), &bytes)?;
            Ok(Reply::Return(S_OK))
        }
        Err(refused) => Ok(Reply::Return(refused)),
    }
}

/// IAudioClient::GetBufferSize。
///
/// # 契約
/// - 拒む: [`told`] の拒むもの
/// - 後: 区画のフレームの数を [`told`] で書く @test(sake::guests wasapiclient::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn get_buffer_size(ctx: &mut Ctx<'_, '_, Winmm>, arguments: (ComObject, Va)) -> Result<Reply, End> {
    told(ctx, "IAudioClient::GetBufferSize", arguments, |stream| Ok(stream.frames.to_le_bytes().to_vec()))
}

/// IAudioClient::GetStreamLatency。
///
/// # 契約
/// - 拒む: [`told`] の拒むもの
/// - 後: 0 を [`told`] で書く。二度目の Initialize を断った後は AUDCLNT_E_DEVICE_INVALIDATED @test(sake::guests wasapiclient::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn get_stream_latency(ctx: &mut Ctx<'_, '_, Winmm>, arguments: (ComObject, Va)) -> Result<Reply, End> {
    told(ctx, "IAudioClient::GetStreamLatency", arguments, |stream| if stream.refused_again { Err(DEVICE_INVALIDATED) } else { Ok(vec![0; 8]) })
}

/// IAudioClient::GetCurrentPadding。
///
/// # 契約
/// - 拒む: [`told`] の拒むもの
/// - 後: 溜まっているフレームの数を [`told`] で書く @test(sake::guests wasapirender::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn get_current_padding(ctx: &mut Ctx<'_, '_, Winmm>, arguments: (ComObject, Va)) -> Result<Reply, End> {
    told(ctx, "IAudioClient::GetCurrentPadding", arguments, |stream| Ok(stream.queued().to_le_bytes().to_vec()))
}

/// IAudioClient::IsFormatSupported。
///
/// # 契約
/// - 拒む: クライアントでないポインタ、排他モード、読めないか測っていない形の形式、書けない出力先なら `End`
/// - 後: 近い形式の出力先が NULL なら E_POINTER。他は出力先に NULL を書いて、NULL の形式は E_POINTER、知らないモードは AUDCLNT_E_UNSUPPORTED_FORMAT、欄の食い違う形式は E_INVALIDARG、受け入れる形式は S_OK。混ぜる形式と違う周波数かチャンネルの数なら、混ぜる形式の新しい写しを書いて S_FALSE @test(sake::guests wasapiclient::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 写しを作った後で書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, (ComObject, ValueType, Va, Va)) -> Result<Reply, End>)]
pub(super) fn is_format_supported(ctx: &mut Ctx<'_, '_, Winmm>, (this, mode, format, closest): (ComObject, ValueType, Va, Va)) -> Result<Reply, End> {
    const API: &str = "IAudioClient::IsFormatSupported";
    client(ctx, API, this.0)?;
    if closest.get() == 0 {
        return Ok(Reply::Return(E_POINTER));
    }
    if format.get() == 0 {
        return refuse(ctx, API, closest.get(), E_POINTER);
    }
    match mode.0 {
        SHARED => {}
        EXCLUSIVE => return Err(unsupported(API, WinmmCase::AudioExclusive)),
        _ => return refuse(ctx, API, closest.get(), UNSUPPORTED_FORMAT),
    }
    match read_format(ctx, API, format.get())?.verdict().map_err(|case| unsupported(API, case))? {
        Verdict::Accepted(_) => refuse(ctx, API, closest.get(), S_OK),
        Verdict::Broken => refuse(ctx, API, closest.get(), E_INVALIDARG),
        Verdict::Different => {
            let block = needs::task_block(ctx, API, &mix())?;
            put(ctx, API, closest.get(), &block.to_le_bytes())?;
            Ok(Reply::Return(S_FALSE))
        }
    }
}

/// IAudioClient::GetMixFormat。
///
/// # 契約
/// - 拒む: クライアントでないポインタ、書けない出力先なら `End`
/// - 後: 出力先が NULL なら E_POINTER。他は混ぜる形式の新しい写しを書いて S_OK で、プロセスで初めの問い合わせなら最後のエラーは 0 @test(sake::guests wasapiclient::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 写しを作った後で書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn get_mix_format(ctx: &mut Ctx<'_, '_, Winmm>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IAudioClient::GetMixFormat";
    client(ctx, API, this.0)?;
    if out.get() == 0 {
        return Ok(Reply::Return(E_POINTER));
    }
    let block = needs::task_block(ctx, API, &mix())?;
    put(ctx, API, out.get(), &block.to_le_bytes())?;
    if !core::mem::replace(&mut ctx.dll_mut().audio.mixed, true) {
        ctx.set_last_error(WinError::SUCCESS)?;
    }
    Ok(Reply::Return(S_OK))
}

/// IAudioClient::GetDevicePeriod。
///
/// # 契約
/// - 拒む: クライアントでないポインタ、書けない出力先なら `End`
/// - 後: 両方の出力先が NULL なら E_POINTER。他は NULL でない出力先に 10 ミリ秒を書いて S_OK @test(sake::guests wasapiclient::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, (ComObject, Va, Va)) -> Result<Reply, End>)]
pub(super) fn get_device_period(ctx: &mut Ctx<'_, '_, Winmm>, (this, usual, least): (ComObject, Va, Va)) -> Result<Reply, End> {
    const API: &str = "IAudioClient::GetDevicePeriod";
    client(ctx, API, this.0)?;
    if usual.get() == 0 && least.get() == 0 {
        return Ok(Reply::Return(E_POINTER));
    }
    for out in [usual, least] {
        if out.get() != 0 {
            put(ctx, API, out.get(), &PERIOD.to_le_bytes())?;
        }
    }
    Ok(Reply::Return(S_OK))
}

/// IAudioClient::Start。
///
/// # 契約
/// - 拒む: クライアントでないポインタなら `End`
/// - 後: 用意していなければ AUDCLNT_E_NOT_INITIALIZED、鳴っていれば AUDCLNT_E_NOT_STOPPED。他は鳴らし始めて S_OK @test(sake::guests wasapirender::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn start(ctx: &mut Ctx<'_, '_, Winmm>, (this,): (ComObject,)) -> Result<Reply, End> {
    let client = client(ctx, "IAudioClient::Start", this.0)?;
    let now = ctx.now();
    catch_up(ctx, client);
    Ok(Reply::Return(match current(ctx, client) {
        None => NOT_INITIALIZED,
        Some(stream) => if stream.start(now) { S_OK } else { NOT_STOPPED },
    }))
}

/// IAudioClient::Stop。
///
/// # 契約
/// - 拒む: クライアントでないポインタなら `End`
/// - 後: 用意していなければ AUDCLNT_E_NOT_INITIALIZED、止まっていれば S_FALSE。他は溜まりを残して止めて S_OK @test(sake::guests wasapirender::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn stop(ctx: &mut Ctx<'_, '_, Winmm>, (this,): (ComObject,)) -> Result<Reply, End> {
    let client = client(ctx, "IAudioClient::Stop", this.0)?;
    catch_up(ctx, client);
    Ok(Reply::Return(match current(ctx, client) {
        None => NOT_INITIALIZED,
        Some(stream) => if stream.stop() { S_OK } else { S_FALSE },
    }))
}

/// IAudioClient::Reset。
///
/// # 契約
/// - 拒む: クライアントでないポインタなら `End`
/// - 後: 用意していなければ AUDCLNT_E_NOT_INITIALIZED、鳴っていれば AUDCLNT_E_NOT_STOPPED、区画を貸してあれば AUDCLNT_E_BUFFER_OPERATION_PENDING (プロセスで初めなら最後のエラーは 0)。他は溜まりを捨てて S_OK @test(sake::guests wasapirender::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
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

/// IAudioClient::SetEventHandle。
///
/// # 契約
/// - 拒む: クライアントでないポインタ、NULL でないハンドルなら `End`
/// - 後: NULL のハンドルは E_INVALIDARG @test(sake::guests wasapiclient::the_default_host_matches_windows)
/// - 変える: なし
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, (ComObject, KernelHandle)) -> Result<Reply, End>)]
pub(super) fn set_event_handle(ctx: &mut Ctx<'_, '_, Winmm>, (this, event): (ComObject, KernelHandle)) -> Result<Reply, End> {
    const API: &str = "IAudioClient::SetEventHandle";
    client(ctx, API, this.0)?;
    if event.0 != 0 {
        return Err(unsupported(API, WinmmCase::AudioEvent));
    }
    Ok(Reply::Return(E_INVALIDARG))
}

/// IAudioClient::GetService。
///
/// # 契約
/// - 拒む: クライアントでないポインタ、測っていない IID、書けない出力先なら `End`
/// - 後: 出力先が NULL なら E_POINTER。用意していなければ NULL を書いて AUDCLNT_E_NOT_INITIALIZED。IAudioRenderClient なら、生きている間は同じ出力の面を書いて参照を増やし S_OK。IAudioCaptureClient は AUDCLNT_E_WRONG_ENDPOINT_TYPE、IUnknown と IAudioClient は E_NOINTERFACE で、NULL を書く @test(sake::guests wasapiclient::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 出力の面を作った後で書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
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
        ctx.dll_mut().audio.things.counted_add(render)?;
        render
    } else {
        let render = make(ctx, Thing::Render(client))?;
        let audio = &mut ctx.dll_mut().audio;
        audio.things.counted_add(client)?;
        audio.streams.get_mut(&client).ok_or(state("用意した流れが無い"))?.render = Some(render);
        render
    };
    put(ctx, API, out.get(), &render.to_le_bytes())?;
    Ok(Reply::Return(S_OK))
}

/// 出力の面 `this` のクライアント。
///
/// # 契約
/// - 拒む: 出力の面でなければ `api` の `End`
/// - 後: 出力の面を渡したクライアント @test(sake::guests wasapirender::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
fn rendered(ctx: &Ctx<'_, '_, Winmm>, api: &'static str, this: u32) -> Result<u32, End> {
    match thing(ctx, api, this)? {
        (_, Thing::Render(client)) => Ok(client),
        _ => Err(unsupported(api, WinmmCase::AudioNotObject)),
    }
}

/// IAudioRenderClient::GetBuffer。
///
/// # 契約
/// - 拒む: 出力の面でないポインタ、書けない出力先なら `End`
/// - 後: 出力先が NULL なら E_POINTER。貸してあれば AUDCLNT_E_OUT_OF_ORDER、空きより多ければ AUDCLNT_E_BUFFER_TOO_LARGE で NULL を書く。0 フレームは NULL を書いて S_OK。他は区画の先頭を書いて S_OK (前に置いた中身は残る) @test(sake::guests wasapirender::the_default_host_matches_windows) @test(sake::guests wasapiface::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 貸した後で書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, (ComObject, DataLength, Va)) -> Result<Reply, End>)]
pub(super) fn get_buffer(ctx: &mut Ctx<'_, '_, Winmm>, (this, frames, out): (ComObject, DataLength, Va)) -> Result<Reply, End> {
    const API: &str = "IAudioRenderClient::GetBuffer";
    let client = rendered(ctx, API, this.0)?;
    if out.get() == 0 {
        return Ok(Reply::Return(E_POINTER));
    }
    catch_up(ctx, client);
    let stream = current(ctx, client).ok_or(state("出力の面の流れが無い"))?;
    let base = stream.base;
    match stream.borrow(frames.0) {
        Lent::Already => refuse(ctx, API, out.get(), OUT_OF_ORDER),
        Lent::Nothing => refuse(ctx, API, out.get(), S_OK),
        Lent::TooMany => refuse(ctx, API, out.get(), BUFFER_TOO_LARGE),
        Lent::Whole => {
            put(ctx, API, out.get(), &base.get().to_le_bytes())?;
            Ok(Reply::Return(S_OK))
        }
    }
}

/// IAudioRenderClient::ReleaseBuffer。
///
/// # 契約
/// - 拒む: 出力の面でないポインタ、測っていない旗、読めない区画なら `End`
/// - 後: 貸していなければ、0 フレームは S_OK、他は AUDCLNT_E_OUT_OF_ORDER。貸してあれば、旗 4 は E_INVALIDARG、貸した数より多ければ AUDCLNT_E_INVALID_SIZE で、貸したまま。他は区画の頭の `frames` フレーム (無音の旗なら無音) を溜まりに足して S_OK @test(sake::guests wasapirender::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 返した後で区画を読む途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, (ComObject, DataLength, Flags)) -> Result<Reply, End>)]
pub(super) fn release_buffer(ctx: &mut Ctx<'_, '_, Winmm>, (this, frames, flags): (ComObject, DataLength, Flags)) -> Result<Reply, End> {
    const API: &str = "IAudioRenderClient::ReleaseBuffer";
    let client = rendered(ctx, API, this.0)?;
    let known = match flags.0 {
        0 | SILENT => true,
        4 => false,
        _ => return Err(unsupported(API, WinmmCase::AudioReleaseFlags)),
    };
    catch_up(ctx, client);
    let stream = current(ctx, client).ok_or(state("出力の面の流れが無い"))?;
    let frames = match stream.finish(frames.0, known) {
        Returned::BadFlags => return Ok(Reply::Return(E_INVALIDARG)),
        Returned::NotLent => return Ok(Reply::Return(OUT_OF_ORDER)),
        Returned::TooMany => return Ok(Reply::Return(INVALID_SIZE)),
        Returned::Taken(frames) => frames,
    };
    let (base, size) = (stream.base, frames.saturating_mul(stream.sample.frame()));
    let bytes = if flags.0 == SILENT {
        None
    } else {
        let len = usize::try_from(size).map_err(|_| state("音の長さ"))?;
        Some(abi::read_vec(ctx.process(), ctx.env(), base, len).or_unsupported(API, WinmmCase::UnreadableAudioArgument)?)
    };
    let stream = ctx.dll_mut().audio.streams.get_mut(&client).ok_or(state("出力の面の流れが無い"))?;
    stream.append(frames, bytes.as_deref());
    Ok(Reply::Return(S_OK))
}
