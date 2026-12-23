//! winmm の waveOut の関数の表と処理、通知のスレッドの一回分の処理 ([`service`])。

use crate::win::cases::WinmmCase;
use crate::win::abi::{self, Guest};
use kome::{Deadline, Interruptible, ProcessId, Resource, SignalOp, ThreadId, WaitMode, WaitStart};

use super::device::{Device, FormatError, Pcm, Settled};
use super::needs::{self, Service};
use super::waveinfo::Route;
use super::{Notify, Wave, Winmm};
use crate::end::{End, or_limit};
use crate::guest::{Va, host_len};
use crate::host::{Output, Sound, SoundFormat, SoundStream};
use crate::run::Speakers;
use crate::win::api::{Api, At, api, unsupported};
use crate::win::callback::{Arg, Callback, Then};
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::handles::{Handle, Object};
use crate::win::user32::Hwnd;
use crate::win::{Env, Pending, Reply, Windows, state};

/// 実装している winmm の関数。
pub static APIS: [Api; 11] = [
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
    api!(Winmm, "waveOutGetPosition", wave_out_get_position),
];

/// MMSYSERR_* と WAVERR_*。
const MMSYSERR_NOERROR: u32 = 0;
const MMSYSERR_BADDEVICEID: u32 = 2;
const MMSYSERR_INVALHANDLE: u32 = 5;
const MMSYSERR_INVALPARAM: u32 = 11;
const WAVERR_BADFORMAT: u32 = 32;
const WAVERR_STILLPLAYING: u32 = 33;
const WAVERR_UNPREPARED: u32 = 34;
/// waveOutOpen の指定。
const WAVE_FORMAT_QUERY: u32 = 0x0000_0001;
const CALLBACK_TYPE: u32 = 0x0007_0000;
const CALLBACK_NULL: u32 = 0x0000_0000;
const CALLBACK_WINDOW: u32 = 0x0001_0000;
const CALLBACK_THREAD: u32 = 0x0002_0000;
const CALLBACK_FUNCTION: u32 = 0x0003_0000;
const CALLBACK_EVENT: u32 = 0x0005_0000;
/// WAVEHDR の dwFlags。
const WHDR_DONE: u32 = 0x0000_0001;
const WHDR_PREPARED: u32 = 0x0000_0002;
const WHDR_BEGINLOOP: u32 = 0x0000_0004;
const WHDR_ENDLOOP: u32 = 0x0000_0008;
const WHDR_INQUEUE: u32 = 0x0000_0010;
/// WAVEHDR の大きさと、dwFlags の位置。
const WAVEHDR_LEN: u32 = 32;
const FLAGS_AT: u32 = 16;
/// MMTIME の大きさと単位。
const MMTIME_LEN: u32 = 12;
const TIME_MS: u32 = 0x0001;
const TIME_SAMPLES: u32 = 0x0002;
const TIME_BYTES: u32 = 0x0004;
/// 通知のメッセージ (MM_WOM_* と WOM_* は同じ番号)。
const WOM_OPEN: u32 = 0x3BB;
const WOM_CLOSE: u32 = 0x3BC;
const WOM_DONE: u32 = 0x3BD;
/// 通知のスレッドの一回の処理で、待ちが直ちに解けてやり直す回数の上限。
pub(super) const RETRIES: u32 = 4;

/// ゲストの 32 ビットの語を読む。読めなければ `None`。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: 読めれば `addr` からの `N` 個の小さい端の語、読めなければ `None`
/// - 変える: env
/// - 失敗: 変えうる env — 読むために `Env::mem` で書き換えられる形で借りる。ゲストの状態は変えない
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(ProcessId, &mut Env, u32) -> Result<Option<[u32; N]>, End>)]
pub(super) fn read_words<const N: usize>(process: ProcessId, env: &mut Env<'_>, addr: u32) -> Result<Option<[u32; N]>, End> {
    let mut bytes = vec![0u8; N.saturating_mul(4)];
    if abi::read_into(process, env, Va::new(addr), &mut bytes).or_fault()?.is_err() {
        return Ok(None);
    }
    let mut words = [0u32; N];
    for (word, chunk) in words.iter_mut().zip(bytes.as_chunks::<4>().0) {
        *word = u32::from_le_bytes(*chunk);
    }
    Ok(Some(words))
}

/// ゲストへ 32 ビットの語を書く。書けなければ `false`。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: 書ければ `true`、書けなければ `false`
/// - 変える: env
/// - 失敗: 変えうる env — 書く途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 数えたことを覚えた後で最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: 整数を受け取らず返さない
#[flux_rs::spec(fn(&mut Ctx<Winmm>) -> Result<(), End>)]
fn counted(ctx: &mut Ctx<'_, '_, Winmm>) -> Result<(), End> {
    if ctx.dll_mut().count() { ctx.set_last_error(WinError::SUCCESS) } else { Ok(()) }
}

/// # 契約
/// - 拒む: [`counted`] の拒むもの
/// - 後: sake の機械に録音の装置は無いので 0。最後のエラーは [`counted`] @test(sake::guests oncewavein::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: 整数を受け取らず、返すのは 0
#[flux_rs::spec(fn(&mut Ctx<Winmm>, ()) -> Result<Reply, End>)]
fn wave_in_get_num_devs(ctx: &mut Ctx<'_, '_, Winmm>, (): ()) -> Result<Reply, End> {
    counted(ctx)?;
    Ok(Reply::Return(0))
}

/// # 契約
/// - 拒む: [`counted`] の拒むもの
/// - 後: 仮想の音の装置があれば 1、無ければ 0。最後のエラーは [`counted`] @test(sake::guests oncewavein::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
fn wave_out_get_num_devs(ctx: &mut Ctx<'_, '_, Winmm>, (): ()) -> Result<Reply, End> {
    counted(ctx)?;
    Ok(Reply::Return(match ctx.dll().speakers {
        Speakers::Virtual => 1,
        Speakers::None => 0,
    }))
}

/// WAVEFORMATEX を読んで確かめる。
///
/// # 契約
/// - 拒む: 読めない WAVEFORMATEX か、3 チャンネル以上なら `End`
/// - 後: 確かめた形式。形式の誤りなら WAVERR_BADFORMAT
/// - 変える: env
/// - 失敗: 変えうる env — 読むために `Env::mem` で書き換えられる形で借りる。ゲストの状態は変えない
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(ProcessId, &mut Env, &str, u32) -> Result<Result<Pcm, u32>, End>)]
fn format(process: ProcessId, env: &mut Env<'_>, api: &'static str, addr: u32) -> Result<Result<Pcm, u32>, End> {
    let words = read_words::<4>(process, env, addr)?.ok_or(unsupported(api, WinmmCase::UnreadableWaveFormat))?;
    let [tag_channels, rate, avg, align_bits] = words;
    let [tag_low, tag_high, channels_low, channels_high] = tag_channels.to_le_bytes();
    let [align_low, align_high, bits_low, bits_high] = align_bits.to_le_bytes();
    let pcm = Pcm::new(
        u16::from_le_bytes([tag_low, tag_high]),
        u16::from_le_bytes([channels_low, channels_high]),
        rate,
        avg,
        u16::from_le_bytes([align_low, align_high]),
        u16::from_le_bytes([bits_low, bits_high]),
    );
    match pcm {
        Ok(pcm) => Ok(Ok(pcm)),
        Err(FormatError::Bad) => Ok(Err(WAVERR_BADFORMAT)),
        Err(FormatError::Unsupported(case)) => Err(unsupported(api, case)),
    }
}

/// 通知の仕方を読む。
///
/// # 契約
/// - 拒む: イベントでないハンドルの CALLBACK_EVENT、無いウィンドウの CALLBACK_WINDOW、CALLBACK_THREAD、知らない種類なら `End`
/// - 後: 何もしない・イベント・ウィンドウ・手続きの通知の仕方
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&Ctx<Winmm>, &str, u32, u32, u32) -> Result<Notify, End>)]
fn notify(ctx: &Ctx<'_, '_, Winmm>, api: &'static str, kind: u32, callback: u32, instance: u32) -> Result<Notify, End> {
    match kind {
        CALLBACK_NULL => Ok(Notify::Nothing),
        CALLBACK_EVENT => match ctx.core().handles.get(Handle(callback)) {
            Some(Object::Event(event)) => Ok(Notify::Event(event.object)),
            Some(Object::Null | Object::Pipe(_) | Object::ConsoleOutput(_) | Object::File(_) | Object::Key(..) | Object::Thread(_) | Object::Process(_) | Object::Mutex(_) | Object::Semaphore(_) | Object::Timer(_) | Object::ChildProcess(_) | Object::ChildThread(_) | Object::Token(_) | Object::Socket(_) | Object::Section(..) | Object::Snapshot(_) | Object::Change(_) | Object::Port(_) | Object::Desktop | Object::Station) | None => {
                Err(unsupported(api, WinmmCase::CallbackEventNotEvent))
            }
        },
        CALLBACK_WINDOW => {
            if needs::window_exists(ctx, Hwnd(callback)) { Ok(Notify::Window(Hwnd(callback))) } else { Err(unsupported(api, WinmmCase::CallbackWindowMissing)) }
        }
        CALLBACK_FUNCTION => Ok(Notify::Function { proc_addr: callback, instance }),
        CALLBACK_THREAD => Err(unsupported(api, WinmmCase::CallbackThread)),
        _ => Err(unsupported(api, WinmmCase::UnknownNotification)),
    }
}

/// # 契約
/// - 拒む: WAVE_ALLOWSYNC・WAVE_MAPPED・WAVE_FORMAT_DIRECT、`format` と `notify` の拒むもの、書けない HWAVEOUT の出力先なら `End`。ハンドルや資源が尽きれば `Limit`
/// - 後: Windows と同じ順で、出力先が NULL なら MMSYSERR_INVALPARAM、装置が無いか番号が違えば MMSYSERR_BADDEVICEID、形式の誤りなら WAVERR_BADFORMAT、問い合わせなら MMSYSERR_NOERROR。他は通知のスレッドと起こす印を作り、HWAVEOUT を書き、装置を登録してホストへ開いたと知らせ、最後のエラーを 0 にして WOM_OPEN を届ける @test(sake::guests waveinfo::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 通知のスレッドと起こす印を作った後で HWAVEOUT を書けずに止まる
/// - 順序: 出力先・装置の番号・形式の順に確かめ、HWAVEOUT を書いてから装置を登録し、その後で WOM_OPEN を届ける
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, (u32, u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
fn wave_out_open(ctx: &mut Ctx<'_, '_, Winmm>, (out, device, format_addr, callback, instance, flags): (u32, u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "waveOutOpen";
    let query = flags & WAVE_FORMAT_QUERY != 0;
    if flags & !(WAVE_FORMAT_QUERY | CALLBACK_TYPE) != 0 {
        return Err(unsupported(API, WinmmCase::WaveOpenFlags));
    }
    // 調べる順は Windows 実機と同じ: 出力先の NULL、装置の番号、形式。
    if !query && out == 0 {
        return Ok(Reply::Return(MMSYSERR_INVALPARAM));
    }
    // 装置が無ければ、どの番号も WAVE_MAPPER も無い装置 (Windows 実機: 音の装置の無い CI)。
    let route = match ctx.dll().speakers {
        Speakers::None => None,
        Speakers::Virtual => Route::of(device),
    };
    let Some(route) = route else { return Ok(Reply::Return(MMSYSERR_BADDEVICEID)) };
    let (_, core, env) = ctx.parts();
    let pcm = match format(core.process, env, API, format_addr)? {
        Ok(pcm) => pcm,
        Err(code) => return Ok(Reply::Return(code)),
    };
    if query {
        return Ok(Reply::Return(MMSYSERR_NOERROR));
    }
    let notify = notify(ctx, API, flags & CALLBACK_TYPE, callback, instance)?;
    let handle = ctx.dll_mut().take_handle().ok_or(End::Limit(Resource::Objects))?;
    let (service, wake) = needs::spawn_service(ctx, Service::Wave, handle)?;
    let (winmm, core, env) = ctx.parts();
    if !write_word(core.process, env, out, handle)? {
        return Err(unsupported(API, WinmmCase::UnwritableWaveOutOut));
    }
    winmm.services.insert(service, handle);
    winmm.waves.insert(handle, Wave { device: Device::new(pcm), route, notify, service, wake, calls: std::collections::VecDeque::new(), closed: false });
    env.outputs.push(Output::Sound(Sound::Open { stream: SoundStream(handle), format: SoundFormat { rate: pcm.rate(), channels: pcm.channels(), bits: pcm.bits() } }));
    ctx.set_last_error(WinError::SUCCESS)?;
    announce(ctx, handle, WOM_OPEN)
}

/// 開いた・閉じたの通知 (呼んだスレッドで、関数から戻る前に届ける)。
///
/// # 契約
/// - 拒む: 装置が無ければ内部の不変条件の違反
/// - 後: 手続きの通知なら呼んで MMSYSERR_NOERROR を返す答え。他は今届けて MMSYSERR_NOERROR
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 届ける途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, u32, u32) -> Result<Reply, End>)]
fn announce(ctx: &mut Ctx<'_, '_, Winmm>, handle: u32, message: u32) -> Result<Reply, End> {
    let notify = ctx.dll().waves.get(&handle).map(|wave| wave.notify).ok_or(state("装置が無い"))?;
    match notify {
        Notify::Function { proc_addr, instance } => {
            let args = [handle, message, instance, 0, 0].map(Arg::Value).to_vec();
            Ok(Reply::Call(Callback { target: proc_addr, args, then: Then::Value(MMSYSERR_NOERROR) }))
        }
        Notify::Nothing | Notify::Event(_) | Notify::Window(_) => {
            deliver(ctx, handle, notify, message, 0)?;
            Ok(Reply::Return(MMSYSERR_NOERROR))
        }
    }
}

/// イベントとウィンドウへの通知を届ける (手続きの通知は呼ぶ側が扱う)。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: イベントなら印を立て、ウィンドウなら持ち主のスレッドへメッセージを積む (無いウィンドウなら何もしない)。何もしない・手続きの通知は何もしない
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 積む途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, u32, Notify, u32, u32) -> Result<(), End>)]
fn deliver(ctx: &mut Ctx<'_, '_, Winmm>, handle: u32, notify: Notify, message: u32, param: u32) -> Result<(), End> {
    match notify {
        Notify::Nothing | Notify::Function { .. } => Ok(()),
        Notify::Event(object) => {
            let (_, core, env) = ctx.parts();
            env.kernel.signal(core.process, object, SignalOp::Set(1))?;
            Ok(())
        }
        Notify::Window(hwnd) => needs::post_to_window(ctx, hwnd, message, handle, param),
    }
}

/// 装置を今まで進め、鳴らした音をホストへ渡し、返ったバッファに印を付けて通知する。
/// 手続きの通知は通知のスレッドの列へ積み、そのスレッドを起こす。
///
/// # 契約
/// - 拒む: 鳴らす前に読めなくなったバッファか WAVEHDR なら `End`。装置が無ければ内部の不変条件の違反
/// - 後: 装置を今まで進めて進めた印を返し、鳴らした区間の音を順にホストへ渡し、返ったバッファに WHDR_DONE を付けて通知する (手続きの通知は通知のスレッドの列へ積んで起こす)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 装置を進めた後で音を読めずに止まる
/// - 順序: 鳴らした音を全て渡してから、返ったバッファを送った順に通知する
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, u32) -> Result<Settled, End>)]
fn settle(ctx: &mut Ctx<'_, '_, Winmm>, handle: u32) -> Result<Settled, End> {
    let (winmm, core, env) = ctx.parts();
    let now = env.kernel.now();
    let wave = winmm.waves.get_mut(&handle).ok_or(state("装置が無い"))?;
    let (progress, settled) = wave.device.advance(now);
    let (notify, wake) = (wave.notify, wave.wake);
    for (data, len) in progress.played {
        let mut bytes = vec![0u8; host_len(len)];
        // ゲストがバッファを外していれば、鳴らす音は無音とみなさずに実行を止める。
        if abi::read_into(core.process, env, Va::new(data), &mut bytes).or_fault()?.is_err() {
            return Err(unsupported("waveOutWrite", WinmmCase::BufferUnreadableBeforePlay));
        }
        env.outputs.push(Output::Sound(Sound::Play { stream: SoundStream(handle), at: now, bytes }));
    }
    for header in progress.done {
        let (winmm, core, env) = ctx.parts();
        mark_done(core.process, env, header)?;
        if let Notify::Function { .. } = notify {
            winmm.waves.get_mut(&handle).ok_or(state("装置が無い"))?.calls.push_back((WOM_DONE, header));
            env.kernel.signal(core.process, wake, SignalOp::Set(1))?;
        } else {
            deliver(ctx, handle, notify, WOM_DONE, header)?;
        }
    }
    Ok(settled)
}

/// 返ったバッファの dwFlags: WHDR_DONE を立て、WHDR_INQUEUE を下ろす。
///
/// # 契約
/// - 拒む: 返す前に WAVEHDR を読めないか書けなければ `End`
/// - 後: dwFlags の WHDR_DONE を立て、WHDR_INQUEUE を下ろす
/// - 変える: env
/// - 失敗: 変えうる env — 書く途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(ProcessId, &mut Env, u32) -> Result<(), End>)]
fn mark_done(process: ProcessId, env: &mut Env<'_>, header: u32) -> Result<(), End> {
    let at = header.wrapping_add(FLAGS_AT);
    let flags = read_words::<1>(process, env, at)?.ok_or(unsupported("waveOutWrite", WinmmCase::WaveHeaderUnreadableBeforeReturn))?;
    let [flags] = flags;
    if !write_word(process, env, at, (flags | WHDR_DONE) & !WHDR_INQUEUE)? {
        return Err(unsupported("waveOutWrite", WinmmCase::WaveHeaderUnreadableBeforeReturn));
    }
    Ok(())
}

/// 開いている装置。無ければ MMSYSERR_INVALHANDLE を返す。
///
/// # 契約
/// - 拒む: 無いか閉じた装置なら MMSYSERR_INVALHANDLE を返す答え
/// - 後: 開いている装置がある
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(&Winmm, u32) -> Result<(), Reply>)]
fn wave_of(winmm: &Winmm, handle: u32) -> Result<(), Reply> {
    match winmm.waves.get(&handle) {
        Some(wave) if !wave.closed => Ok(()),
        Some(_) | None => Err(Reply::Return(MMSYSERR_INVALHANDLE)),
    }
}

/// 通知のスレッドを起こす。
///
/// # 契約
/// - 拒む: 装置が無ければ内部の不変条件の違反。kome の失敗なら `End`
/// - 後: 通知のスレッドの起こす印を立てる
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 印を立てる途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, u32) -> Result<(), End>)]
fn wake(ctx: &mut Ctx<'_, '_, Winmm>, handle: u32) -> Result<(), End> {
    let (winmm, core, env) = ctx.parts();
    let wake = winmm.waves.get(&handle).map(|wave| wave.wake).ok_or(state("装置が無い"))?;
    env.kernel.signal(core.process, wake, SignalOp::Set(1))?;
    Ok(())
}

/// # 契約
/// - 拒む: `settle` の拒むもの
/// - 後: 無い装置なら MMSYSERR_INVALHANDLE、列にバッファが残れば WAVERR_STILLPLAYING。他は閉じた印を付けてホストへ知らせ、通知のスレッドを起こして WOM_CLOSE を届ける
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 装置を進めた後か、閉じた後で届ける途中で止まる
/// - 順序: 装置を進めてから列を確かめ、閉じてから WOM_CLOSE を届ける
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, (u32,)) -> Result<Reply, End>)]
fn wave_out_close(ctx: &mut Ctx<'_, '_, Winmm>, (handle,): (u32,)) -> Result<Reply, End> {
    if let Err(reply) = wave_of(ctx.dll(), handle) {
        return Ok(reply);
    }
    settle(ctx, handle)?;
    let (winmm, _, env) = ctx.parts();
    let wave = winmm.waves.get_mut(&handle).ok_or(state("装置が無い"))?;
    if wave.device.busy() {
        return Ok(Reply::Return(WAVERR_STILLPLAYING));
    }
    wave.closed = true;
    if !winmm.any_open() {
        winmm.loudness.all_closed();
    }
    env.outputs.push(Output::Sound(Sound::Close { stream: SoundStream(handle) }));
    wake(ctx, handle)?;
    announce(ctx, handle, WOM_CLOSE)
}

/// WAVEHDR の (lpData, dwBufferLength, dwFlags, dwLoops)。
///
/// # 契約
/// - 拒む: WAVEHDR より小さい大きさか、読めない WAVEHDR なら `End`
/// - 後: WAVEHDR の (lpData, dwBufferLength, dwFlags, dwLoops)
/// - 変える: env
/// - 失敗: 変えうる env — 読むために `Env::mem` で書き換えられる形で借りる。ゲストの状態は変えない
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(ProcessId, &mut Env, &str, u32, u32) -> Result<[u32; 4], End>)]
fn header(process: ProcessId, env: &mut Env<'_>, api: &'static str, addr: u32, size: u32) -> Result<[u32; 4], End> {
    if size < WAVEHDR_LEN {
        return Err(unsupported(api, WinmmCase::WaveHeaderTooSmall));
    }
    let words = read_words::<6>(process, env, addr)?.ok_or(unsupported(api, WinmmCase::UnreadableWaveHeader))?;
    let [data, len, _, _, flags, loops] = words;
    Ok([data, len, flags, loops])
}

/// # 契約
/// - 拒む: 書けない WAVEHDR なら `End`
/// - 後: dwFlags を `flags` にする
/// - 変える: env
/// - 失敗: 変えうる env — 書く途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(ProcessId, &mut Env, &str, u32, u32) -> Result<(), End>)]
fn set_flags(process: ProcessId, env: &mut Env<'_>, api: &'static str, addr: u32, flags: u32) -> Result<(), End> {
    if write_word(process, env, addr.wrapping_add(FLAGS_AT), flags)? { Ok(()) } else { Err(unsupported(api, WinmmCase::UnwritableWaveHeader)) }
}

/// # 契約
/// - 拒む: `header` の拒むものか、書けない WAVEHDR なら `End`
/// - 後: 無い装置なら MMSYSERR_INVALHANDLE。他は WHDR_PREPARED を立てて MMSYSERR_NOERROR
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, (u32, u32, u32)) -> Result<Reply, End>)]
fn wave_out_prepare_header(ctx: &mut Ctx<'_, '_, Winmm>, (handle, addr, size): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "waveOutPrepareHeader";
    let (winmm, core, env) = ctx.parts();
    if let Err(reply) = wave_of(winmm, handle) {
        return Ok(reply);
    }
    let [_, _, flags, _] = header(core.process, env, API, addr, size)?;
    set_flags(core.process, env, API, addr, flags | WHDR_PREPARED)?;
    Ok(Reply::Return(MMSYSERR_NOERROR))
}

/// # 契約
/// - 拒む: `settle` と `header` の拒むものか、書けない WAVEHDR なら `End`
/// - 後: 無い装置なら MMSYSERR_INVALHANDLE、列にあれば WAVERR_STILLPLAYING。他は WHDR_PREPARED を下ろして MMSYSERR_NOERROR
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 装置を進めた後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, (u32, u32, u32)) -> Result<Reply, End>)]
fn wave_out_unprepare_header(ctx: &mut Ctx<'_, '_, Winmm>, (handle, addr, size): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "waveOutUnprepareHeader";
    if let Err(reply) = wave_of(ctx.dll(), handle) {
        return Ok(reply);
    }
    settle(ctx, handle)?;
    let (winmm, core, env) = ctx.parts();
    let [_, _, flags, _] = header(core.process, env, API, addr, size)?;
    let queued = winmm.waves.get(&handle).is_some_and(|wave| wave.device.queued(addr));
    if queued {
        return Ok(Reply::Return(WAVERR_STILLPLAYING));
    }
    set_flags(core.process, env, API, addr, flags & !WHDR_PREPARED)?;
    Ok(Reply::Return(MMSYSERR_NOERROR))
}

/// # 契約
/// - 拒む: `header` と `settle` の拒むもの、WHDR_BEGINLOOP・WHDR_ENDLOOP、列にあるバッファ、フレームの倍数でない長さ、書けない WAVEHDR なら `End`
/// - 後: 無い装置なら MMSYSERR_INVALHANDLE、準備していなければ WAVERR_UNPREPARED。他は WHDR_INQUEUE を立てて装置の列の終わりへ足し、通知のスレッドを起こして MMSYSERR_NOERROR
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 装置を進めた後で拒む
/// - 順序: 装置を進めてから、WHDR_INQUEUE を書き、列へ足して起こす
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, (u32, u32, u32)) -> Result<Reply, End>)]
fn wave_out_write(ctx: &mut Ctx<'_, '_, Winmm>, (handle, addr, size): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "waveOutWrite";
    let (winmm, core, env) = ctx.parts();
    if let Err(reply) = wave_of(winmm, handle) {
        return Ok(reply);
    }
    let [data, len, flags, _] = header(core.process, env, API, addr, size)?;
    if flags & WHDR_PREPARED == 0 {
        return Ok(Reply::Return(WAVERR_UNPREPARED));
    }
    if flags & (WHDR_BEGINLOOP | WHDR_ENDLOOP) != 0 {
        return Err(unsupported(API, WinmmCase::WaveLoop));
    }
    let settled = settle(ctx, handle)?;
    let (winmm, core, env) = ctx.parts();
    let wave = winmm.waves.get_mut(&handle).ok_or(state("装置が無い"))?;
    if wave.device.queued(addr) {
        return Err(unsupported(API, WinmmCase::ResendQueuedBuffer));
    }
    let block = u32::from(wave.device.pcm().block());
    if !len.is_multiple_of(block) {
        return Err(unsupported(API, WinmmCase::LengthNotFrameMultiple));
    }
    set_flags(core.process, env, API, addr, (flags | WHDR_INQUEUE) & !WHDR_DONE)?;
    winmm.waves.get_mut(&handle).ok_or(state("装置が無い"))?.device.write(addr, data, len, settled);
    wake(ctx, handle)?;
    Ok(Reply::Return(MMSYSERR_NOERROR))
}

/// 一時停止・再開・リセットの共通の形。
///
/// # 契約
/// - 拒む: `settle` と `mark_done` の拒むもの
/// - 後: 無い装置なら MMSYSERR_INVALHANDLE。他は装置を進めてから `change` を行い、返ったバッファを送った順に通知して、通知のスレッドを起こす
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 装置を進めた後か、通知する途中で止まる
/// - 順序: 進めてから変え、返ったバッファを通知してから起こす
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, u32, fn(&mut Device, Settled) -> Vec<u32>) -> Result<Reply, End>)]
fn control(ctx: &mut Ctx<'_, '_, Winmm>, handle: u32, change: fn(&mut Device, Settled) -> Vec<u32>) -> Result<Reply, End> {
    if let Err(reply) = wave_of(ctx.dll(), handle) {
        return Ok(reply);
    }
    let settled = settle(ctx, handle)?;
    let wave = ctx.dll_mut().waves.get_mut(&handle).ok_or(state("装置が無い"))?;
    let done = change(&mut wave.device, settled);
    let notify = wave.notify;
    for header in done {
        let (winmm, core, env) = ctx.parts();
        mark_done(core.process, env, header)?;
        if let Notify::Function { .. } = notify {
            winmm.waves.get_mut(&handle).ok_or(state("装置が無い"))?.calls.push_back((WOM_DONE, header));
        } else {
            deliver(ctx, handle, notify, WOM_DONE, header)?;
        }
    }
    wake(ctx, handle)?;
    Ok(Reply::Return(MMSYSERR_NOERROR))
}

/// # 契約
/// - 拒む: `control` の拒むもの
/// - 後: 今の位置で一時停止して MMSYSERR_NOERROR
/// - 変える: ctx
/// - 失敗: 変えうる ctx — `control` の失敗
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, (u32,)) -> Result<Reply, End>)]
fn wave_out_pause(ctx: &mut Ctx<'_, '_, Winmm>, (handle,): (u32,)) -> Result<Reply, End> {
    control(ctx, handle, |device, settled| {
        device.pause(settled);
        Vec::new()
    })
}

/// # 契約
/// - 拒む: `control` の拒むもの
/// - 後: 一時停止を解いて MMSYSERR_NOERROR
/// - 変える: ctx
/// - 失敗: 変えうる ctx — `control` の失敗
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, (u32,)) -> Result<Reply, End>)]
fn wave_out_restart(ctx: &mut Ctx<'_, '_, Winmm>, (handle,): (u32,)) -> Result<Reply, End> {
    control(ctx, handle, |device, settled| {
        device.restart(settled.at());
        Vec::new()
    })
}

/// # 契約
/// - 拒む: `control` の拒むもの
/// - 後: 列の全てのバッファを返して位置を 0 にし、MMSYSERR_NOERROR
/// - 変える: ctx
/// - 失敗: 変えうる ctx — `control` の失敗
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, (u32,)) -> Result<Reply, End>)]
fn wave_out_reset(ctx: &mut Ctx<'_, '_, Winmm>, (handle,): (u32,)) -> Result<Reply, End> {
    control(ctx, handle, |device, _| device.reset())
}

/// # 契約
/// - 拒む: MMTIME より小さい大きさ、読めないか書けない MMTIME、TIME_MS・TIME_BYTES・TIME_SAMPLES 以外の単位なら `End`
/// - 後: 無い装置なら MMSYSERR_INVALHANDLE。他は今の位置をバイト (TIME_MS も Windows と同じくバイト) かサンプルで、下の 32 ビットを書いて MMSYSERR_NOERROR
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, (u32, u32, u32)) -> Result<Reply, End>)]
fn wave_out_get_position(ctx: &mut Ctx<'_, '_, Winmm>, (handle, time, size): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "waveOutGetPosition";
    let (winmm, core, env) = ctx.parts();
    if let Err(reply) = wave_of(winmm, handle) {
        return Ok(reply);
    }
    if size < MMTIME_LEN {
        return Err(unsupported(API, WinmmCase::MmTimeTooSmall));
    }
    let [kind] = read_words::<1>(core.process, env, time)?.ok_or(unsupported(API, WinmmCase::UnreadableMmTime))?;
    let now = env.kernel.now();
    let wave = winmm.waves.get(&handle).ok_or(state("装置が無い"))?;
    let bytes = wave.device.position(now);
    // TIME_MS は、Windows 実機では wType を TIME_BYTES に書き換えてバイト数で答える
    // (guest/audio.golden の position.ms)。
    let (kind, value) = match kind {
        TIME_BYTES | TIME_MS => (TIME_BYTES, bytes),
        TIME_SAMPLES => (TIME_SAMPLES, bytes.checked_div(u64::from(wave.device.pcm().block())).ok_or(state("フレームの大きさが 0"))?),
        _ => return Err(unsupported(API, WinmmCase::OtherTimeUnit)),
    };
    if !write_word(core.process, env, time, kind)? {
        return Err(unsupported(API, WinmmCase::UnwritableMmTime));
    }
    // DWORD に収まらない位置は 2^32 で回る。
    let low = u32::try_from(value & 0xFFFF_FFFF).map_err(|_| state("下の 32 ビット"))?;
    if !write_word(core.process, env, time.wrapping_add(4), low)? {
        return Err(unsupported(API, WinmmCase::UnwritableMmTime));
    }
    Ok(Reply::Return(MMSYSERR_NOERROR))
}

/// 通知のスレッドの一回分: 装置を進めて通知し、手続きの通知があれば呼び、無ければ次の知らせか
/// 次のバッファの返る時刻まで待つ。閉じた装置なら、スレッドを終える。
///
/// # 契約
/// - 拒む: `settle` の拒むもの。装置かスレッドが無いか、待ちが何も無いのに解け続ければ内部の不変条件の違反
/// - 後: 開いていれば装置を進める。手続きの通知が積まれていれば一つ呼ぶ。閉じていれば装置と起こす印を消してスレッドを終える。他は次の知らせか次のバッファの返る時刻まで待つ
/// - 変える: env, win
/// - 失敗: 変えうる env, win — 装置を進めた後で止まる
/// - 順序: 進めてから、手続きの通知、閉じた後始末、待つの順に見る
pub(crate) fn service(win: &mut Windows, env: &mut Env<'_>, thread: ThreadId) -> Result<Reply, End> {
    let eip = crate::win::Windows::wave_service_gate();
    serve_wave(&mut Ctx::new(win, env, At { thread, eip }))
}

/// [`service`] の本体。文脈の位置は通知のスレッドの入口。
///
/// # 契約
/// - 前: 文脈のスレッドは通知のスレッド @caller
/// - 拒む: [`service`] の拒むもの
/// - 後: [`service`] と同じ
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 装置を進めた後で止まる
/// - 順序: [`service`] と同じ
fn serve_wave(ctx: &mut Ctx<'_, '_, Winmm>) -> Result<Reply, End> {
    let thread = ctx.thread();
    let handle = *ctx.dll().services.get(&thread).ok_or(state("装置の無い通知のスレッド"))?;
    for _ in 0..RETRIES {
        let wave = ctx.dll().waves.get(&handle).ok_or(state("装置が無い"))?;
        if !wave.closed {
            settle(ctx, handle)?;
        }
        let (winmm, core, env) = ctx.parts();
        let wave = winmm.waves.get_mut(&handle).ok_or(state("装置が無い"))?;
        if let (Some((message, param)), Notify::Function { proc_addr, instance }) = (wave.calls.front().copied(), wave.notify) {
            wave.calls.pop_front();
            let args = [handle, message, instance, param, 0].map(Arg::Value).to_vec();
            return Ok(Reply::Call(Callback { target: proc_addr, args, then: Then::Wave }));
        }
        if wave.closed {
            let wave = winmm.waves.remove(&handle).ok_or(state("装置が無い"))?;
            winmm.services.remove(&thread);
            env.kernel.release_object(core.process, wave.wake)?;
            env.kernel.terminate_thread(thread, kome::ExitCode::new(0))?;
            return Ok(Reply::Ended);
        }
        let deadline = wave.device.next_due().map_or(Deadline::Never, Deadline::At);
        match or_limit(env.kernel.wait(thread, &[wave.wake], WaitMode::Any, deadline, Interruptible::No))? {
            Ok(WaitStart::Blocked) => return Ok(Reply::Block(Pending::Wave)),
            Ok(WaitStart::Done(_)) => {}
            Err(resource) => return Err(End::Limit(resource)),
        }
    }
    Err(state("通知のスレッドの待ちが何も無いのに解け続けた"))
}
