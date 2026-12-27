//! winmm の waveOut の関数の表と処理、通知のスレッドの一回分の処理 ([`service`])。

mod playback;
use self::playback::{wave_out_close, wave_out_pause, wave_out_restart, wave_out_reset, wave_out_get_position, wave_out_break_loop};
mod notices;
use self::notices::{announce, deliver, settle, mark_done, wake};
pub(super) use self::notices::{serve};
mod headers;
use self::headers::{wave_out_prepare_header, wave_out_unprepare_header, wave_out_write};
use sake_winmm_core::flags::{CallbackKind, callback_kind, unaccepted};
use sake::win::args::{DeviceNumber, Flags, Param};
use crate::cases::WinmmCase;
use sake::win::abi::{self, Guest};
use kome::{ProcessId, Resource};

use super::device::{Device, FormatError, Pcm, WaveFormat};
use super::needs::{self, Service};
use super::waveinfo::Route;
use super::{Notify, Wave, Winmm};
use sake::end::End;
use sake::guest::Va;
use sake::host::{Output, Sound, SoundStream};
use sake::run::Speakers;
use sake::win::api::{Api, api, unsupported};
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::handles::Handle;
use sake::win::args::Hwnd;
use sake::win::{Env, Reply};

/// 実装している winmm の関数。
pub static APIS: [Api; 12] = [
    api!(Winmm, "waveInGetNumDevs", wave_in_get_num_devs, loads WaveDevices),
    api!(Winmm, "waveOutGetNumDevs", wave_out_get_num_devs, loads WaveDevices),
    api!(Winmm, "waveOutOpen", wave_out_open, loads Unmeasured),
    api!(Winmm, "waveOutClose", wave_out_close),
    api!(Winmm, "waveOutPrepareHeader", wave_out_prepare_header),
    api!(Winmm, "waveOutUnprepareHeader", wave_out_unprepare_header),
    api!(Winmm, "waveOutWrite", wave_out_write),
    api!(Winmm, "waveOutPause", wave_out_pause),
    api!(Winmm, "waveOutRestart", wave_out_restart),
    api!(Winmm, "waveOutReset", wave_out_reset),
    api!(Winmm, "waveOutBreakLoop", wave_out_break_loop),
    api!(Winmm, "waveOutGetPosition", wave_out_get_position),
];

/// MMSYSERR_* と WAVERR_*。
const MMSYSERR_NOERROR: u32 = 0;
const MMSYSERR_BADDEVICEID: u32 = 2;
const MMSYSERR_INVALHANDLE: u32 = 5;
const MMSYSERR_INVALFLAG: u32 = 10;
const MMSYSERR_INVALPARAM: u32 = 11;
const WAVERR_BADFORMAT: u32 = 32;
const WAVERR_STILLPLAYING: u32 = 33;
const WAVERR_UNPREPARED: u32 = 34;
/// waveOutOpen の指定。
const WAVE_FORMAT_QUERY: u32 = 0x0000_0001;
const WAVE_MAPPED: u32 = 0x0000_0004;
/// 装置を選ばせる番号 (WAVE_MAPPER)。
const WAVE_MAPPER: u32 = 0xFFFF_FFFF;
/// WAVEHDR の dwFlags。
/// WAVEHDR の大きさと、dwFlags の位置。
const WAVEHDR_LEN: u32 = 32;
const FLAGS_AT: u32 = 16;
/// MMTIME の大きさと単位。
const MMTIME_LEN: u32 = 12;
/// 通知のメッセージ (MM_WOM_* と WOM_* は同じ番号)。
const WOM_OPEN: u32 = 0x3BB;
const WOM_CLOSE: u32 = 0x3BC;
const WOM_DONE: u32 = 0x3BD;
/// 通知のスレッドの一回の処理で、待ちが直ちに解けてやり直す回数の上限。
pub(super) const RETRIES: u32 = 4;

/// ゲストの 32 ビットの語を読む。読めなければ `None`。
#[flux_rs::spec(fn(ProcessId, &mut Env, u32) -> Result<Option<[u32; N]>, End>)]
pub(super) fn read_words<const N: usize>(process: ProcessId, env: &mut Env<'_>, addr: u32) -> Result<Option<[u32; N]>, End> {
    let Ok(bytes) = abi::read_vec(process, env, Va::new(addr), size_of::<[u32; N]>()).or_fault()? else {
        return Ok(None);
    };
    let mut words = [0u32; N];
    for (word, chunk) in words.iter_mut().zip(bytes.as_chunks::<4>().0) {
        *word = u32::from_le_bytes(*chunk);
    }
    Ok(Some(words))
}

/// ゲストへ 32 ビットの語を書く。書けなければ `false`。
#[flux_rs::spec(fn(ProcessId, &mut Env, u32, u32) -> Result<bool, End>)]
pub(super) fn write_word(process: ProcessId, env: &mut Env<'_>, addr: u32, value: u32) -> Result<bool, End> {
    Ok(abi::write_u32(process, env, Va::new(addr), value).or_fault()?.is_ok())
}

/// 装置の数を尋ねた後の最後のエラー: 装置をまだ数えても開いてもいないプロセスなら 0、他は変えない (guest/oncewavein.golden・
/// guest/netmisc.golden の wavein)。
///
/// # 契約
/// - 拒む: 最後のエラーを書けなければ `End`
/// - 後: 初めの問い合わせなら最後のエラーが 0 @test(sake::guests oncewavein::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Winmm>) -> Result<(), End>)]
fn counted(ctx: &mut Ctx<'_, '_, Winmm>) -> Result<(), End> {
    if ctx.dll_mut().count() { ctx.set_last_error(WinError::SUCCESS) } else { Ok(()) }
}

/// # 契約
/// - 拒む: [`counted`] の拒むもの
/// - 後: sake の機械に録音の装置は無いので 0。最後のエラーは [`counted`] @test(sake::guests oncewavein::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, ()) -> Result<Reply, End>)]
fn wave_in_get_num_devs(ctx: &mut Ctx<'_, '_, Winmm>, (): ()) -> Result<Reply, End> {
    counted(ctx)?;
    Ok(Reply::Return(0))
}

/// # 契約
/// - 拒む: [`counted`] の拒むもの
/// - 後: 仮想の音の装置があれば 1、無ければ 0。最後のエラーは [`counted`] @test(sake::guests oncewavein::the_default_host_matches_windows)
fn wave_out_get_num_devs(ctx: &mut Ctx<'_, '_, Winmm>, (): ()) -> Result<Reply, End> {
    counted(ctx)?;
    Ok(Reply::Return(match ctx.core().speakers {
        Speakers::Virtual => 1,
        Speakers::None => 0,
    }))
}

/// WAVEFORMATEX を読んで確かめる。
#[flux_rs::spec(fn(ProcessId, &mut Env, &str, u32) -> Result<Result<Pcm, u32>, End>)]
fn format(process: ProcessId, env: &mut Env<'_>, api: &'static str, addr: u32) -> Result<Result<Pcm, u32>, End> {
    let words = read_words::<4>(process, env, addr)?.ok_or(unsupported(api, WinmmCase::UnreadableWaveFormat))?;
    let [tag_channels, rate, avg, align_bits] = words;
    let [tag_low, tag_high, channels_low, channels_high] = tag_channels.to_le_bytes();
    let [align_low, align_high, bits_low, bits_high] = align_bits.to_le_bytes();
    let pcm = Pcm::new(WaveFormat {
        tag: u16::from_le_bytes([tag_low, tag_high]),
        channels: u16::from_le_bytes([channels_low, channels_high]),
        rate,
        avg,
        block: u16::from_le_bytes([align_low, align_high]),
        bits: u16::from_le_bytes([bits_low, bits_high]),
    });
    match pcm {
        Ok(pcm) => Ok(Ok(pcm)),
        Err(FormatError::Bad) => Ok(Err(WAVERR_BADFORMAT)),
        Err(FormatError::ManyChannels) => Err(unsupported(api, WinmmCase::ThreeOrMoreChannels)),
    }
}

/// 通知の仕方を読む。無いウィンドウは `None`。
fn notify(ctx: &Ctx<'_, '_, Winmm>, flags: u32, callback: u32, instance: u32) -> Option<Notify> {
    Some(match callback_kind(flags) {
        CallbackKind::Nothing => Notify::Nothing,
        CallbackKind::Event => Notify::Event(Handle(callback)),
        CallbackKind::Thread => Notify::Thread(callback),
        CallbackKind::Function | CallbackKind::Window if callback == 0 => Notify::Nothing,
        CallbackKind::Function => Notify::Function { proc_addr: callback, instance },
        CallbackKind::Window if needs::window_exists(ctx, Hwnd(callback)) => Notify::Window(Hwnd(callback)),
        CallbackKind::Window => return None,
    })
}

/// # 契約
/// - 拒む: `format` の拒むもの、書けない HWAVEOUT の出力先なら `End`。ハンドルや資源が尽きれば `Limit`
/// - 後: Windows と同じ順で、無いウィンドウへの知らせなら MMSYSERR_INVALPARAM、受けない指定なら MMSYSERR_INVALFLAG、出力先が NULL なら MMSYSERR_INVALPARAM、装置が無いか番号が違えば MMSYSERR_BADDEVICEID、WAVE_MAPPER に WAVE_MAPPED なら MMSYSERR_INVALFLAG、形式の誤りなら WAVERR_BADFORMAT、問い合わせなら MMSYSERR_NOERROR。他は通知のスレッドと起こす印を作り、HWAVEOUT を書き、装置を登録してホストへ開いたと知らせ、最後のエラーを 0 にして WOM_OPEN を届ける @test(sake::guests waveinfo::the_default_host_matches_windows) @test(sake::guests waveopen::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 通知のスレッドと起こす印を作った後で HWAVEOUT を書けずに止まる
/// - 順序: 知らせ先の窓・指定・出力先・装置の番号・形式の順に確かめ、HWAVEOUT を書いてから装置を登録し、その後で WOM_OPEN を届ける
#[flux_rs::spec(fn(&mut Ctx<Winmm>, (Va, DeviceNumber, Va, Param, Param, Flags)) -> Result<Reply, End>)]
fn wave_out_open(ctx: &mut Ctx<'_, '_, Winmm>, (out, device, format_addr, callback, instance, flags): (Va, DeviceNumber, Va, Param, Param, Flags)) -> Result<Reply, End> {
    const API: &str = "waveOutOpen";
    let query = flags.0 & WAVE_FORMAT_QUERY != 0;
    // 調べる順は Windows 実機と同じ: 知らせ先の窓、受けない指定、出力先の NULL、装置の番号、形式。
    let Some(notify) = notify(ctx, flags.0, callback.0, instance.0) else { return Ok(Reply::Return(MMSYSERR_INVALPARAM)) };
    if unaccepted(flags.0) {
        return Ok(Reply::Return(MMSYSERR_INVALFLAG));
    }
    if !query && out.get() == 0 {
        return Ok(Reply::Return(MMSYSERR_INVALPARAM));
    }
    // 装置が無ければ、どの番号も WAVE_MAPPER も無い装置 (Windows 実機: 音の装置の無い CI)。
    let route = match ctx.core().speakers {
        Speakers::None => None,
        Speakers::Virtual => Route::of(device.0),
    };
    let Some(route) = route else { return Ok(Reply::Return(MMSYSERR_BADDEVICEID)) };
    if flags.0 & WAVE_MAPPED != 0 && device.0 == WAVE_MAPPER {
        return Ok(Reply::Return(MMSYSERR_INVALFLAG));
    }
    let (_, core, env) = ctx.parts();
    let pcm = match format(core.process, env, API, format_addr.get())? {
        Ok(pcm) => pcm,
        Err(code) => return Ok(Reply::Return(code)),
    };
    if query {
        return Ok(Reply::Return(MMSYSERR_NOERROR));
    }
    let handle = ctx.dll_mut().take_handle().ok_or(End::Limit(Resource::Objects))?;
    let (service, wake) = needs::spawn_service(ctx, Service::Wave, handle)?;
    let (winmm, core, env) = ctx.parts();
    if !write_word(core.process, env, out.get(), handle)? {
        return Err(unsupported(API, WinmmCase::UnwritableWaveOutOut));
    }
    winmm.services.insert(service, handle);
    winmm.waves.insert(handle, Wave { device: Device::new(pcm), route, notify, service, wake, calls: std::collections::VecDeque::new(), closed: false });
    env.outputs.push(Output::Sound(Sound::Open { stream: SoundStream(handle), format: super::device::sound(pcm) }));
    ctx.set_last_error(WinError::SUCCESS)?;
    announce(ctx, handle, WOM_OPEN)
}

/// 開いている装置。無ければ MMSYSERR_INVALHANDLE を返す。
fn wave_of(winmm: &Winmm, handle: u32) -> Result<(), Reply> {
    match winmm.waves.get(&handle) {
        Some(wave) if !wave.closed => Ok(()),
        Some(_) | None => Err(Reply::Return(MMSYSERR_INVALHANDLE)),
    }
}
