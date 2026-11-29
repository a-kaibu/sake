//! winmm の waveOut の関数の表と処理、通知のスレッドの一回分の処理 ([`service`])。

use kome::{Deadline, Interruptible, Resource, SignalMode, SignalOp, SignalSpec, ThreadId, WaitMode, WaitStart};

use super::device::{Device, FormatError, Pcm, Settled};
use super::{Notify, Wave};
use crate::end::{End, or_limit};
use crate::guest::{Va, host_len};
use crate::host::{Output, Sound, SoundFormat, SoundStream};
use crate::run::Speakers;
use crate::win::api::{Api, At, api, unsupported};
use crate::win::callback::{Arg, Callback, Then};
use crate::win::handles::{Handle, Object};
use crate::win::user::{Hwnd, Message, millis};
use crate::win::{Env, Pending, Reply, Windows, state};

/// 実装している winmm の関数。
pub static APIS: [Api; 10] = [
    api!("winmm", "waveOutGetNumDevs", wave_out_get_num_devs, 0),
    api!("winmm", "waveOutOpen", wave_out_open, 6),
    api!("winmm", "waveOutClose", wave_out_close, 1),
    api!("winmm", "waveOutPrepareHeader", wave_out_prepare_header, 3),
    api!("winmm", "waveOutUnprepareHeader", wave_out_unprepare_header, 3),
    api!("winmm", "waveOutWrite", wave_out_write, 3),
    api!("winmm", "waveOutPause", wave_out_pause, 1),
    api!("winmm", "waveOutRestart", wave_out_restart, 1),
    api!("winmm", "waveOutReset", wave_out_reset, 1),
    api!("winmm", "waveOutGetPosition", wave_out_get_position, 3),
];

/// MMSYSERR_* と WAVERR_*。
const MMSYSERR_NOERROR: u32 = 0;
const MMSYSERR_BADDEVICEID: u32 = 2;
const MMSYSERR_INVALHANDLE: u32 = 5;
const MMSYSERR_INVALPARAM: u32 = 11;
const WAVERR_BADFORMAT: u32 = 32;
const WAVERR_STILLPLAYING: u32 = 33;
const WAVERR_UNPREPARED: u32 = 34;
/// WAVE_MAPPER。
const WAVE_MAPPER: u32 = 0xFFFF_FFFF;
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
/// 通知のスレッドのスタック。
const SERVICE_STACK: u32 = 0x1_0000;
/// 通知のスレッドの一回の処理で、待ちが直ちに解けてやり直す回数の上限。
const RETRIES: u32 = 4;

/// ゲストの 32 ビットの語を読む。読めなければ `None`。
fn read_words<const N: usize>(win: &Windows, env: &mut Env<'_>, addr: u32) -> Result<Option<[u32; N]>, End> {
    let mut bytes = vec![0u8; N.saturating_mul(4)];
    if env.mem(win.process, |mem| mem.read(Va::new(addr), &mut bytes))?.is_err() {
        return Ok(None);
    }
    let mut words = [0u32; N];
    for (word, chunk) in words.iter_mut().zip(bytes.as_chunks::<4>().0) {
        *word = u32::from_le_bytes(*chunk);
    }
    Ok(Some(words))
}

/// ゲストへ 32 ビットの語を書く。書けなければ `false`。
fn write_word(win: &Windows, env: &mut Env<'_>, addr: u32, value: u32) -> Result<bool, End> {
    Ok(env.mem(win.process, |mem| mem.write_u32(Va::new(addr), value))?.is_ok())
}

fn wave_out_get_num_devs(win: &mut Windows, _: &mut Env<'_>, _: At, []: [u32; 0]) -> Result<Reply, End> {
    Ok(Reply::Return(match win.winmm.speakers {
        Speakers::Virtual => 1,
        Speakers::None => 0,
    }))
}

/// WAVEFORMATEX を読んで確かめる。
fn format(win: &Windows, env: &mut Env<'_>, api: &'static str, addr: u32) -> Result<Result<Pcm, u32>, End> {
    let words = read_words::<4>(win, env, addr)?.ok_or(unsupported(api, "読めない WAVEFORMATEX"))?;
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
fn notify(win: &Windows, api: &'static str, kind: u32, callback: u32, instance: u32) -> Result<Notify, End> {
    match kind {
        CALLBACK_NULL => Ok(Notify::Nothing),
        CALLBACK_EVENT => match win.handles.get(Handle(callback)) {
            Some(Object::Event(object)) => Ok(Notify::Event(object)),
            Some(Object::ConsoleInput | Object::ConsoleOutput(_) | Object::File(_) | Object::Thread(_) | Object::Mutex(_)) | None => {
                Err(unsupported(api, "イベントでないハンドルの CALLBACK_EVENT"))
            }
        },
        CALLBACK_WINDOW => match win.user.window(callback) {
            Some(_) => Ok(Notify::Window(Hwnd(callback))),
            None => Err(unsupported(api, "無いウィンドウの CALLBACK_WINDOW")),
        },
        CALLBACK_FUNCTION => Ok(Notify::Function { proc_addr: callback, instance }),
        CALLBACK_THREAD => Err(unsupported(api, "CALLBACK_THREAD")),
        _ => Err(unsupported(api, "知らない種類の通知")),
    }
}

fn wave_out_open(win: &mut Windows, env: &mut Env<'_>, _: At, [out, device, format_addr, callback, instance, flags]: [u32; 6]) -> Result<Reply, End> {
    const API: &str = "waveOutOpen";
    let query = flags & WAVE_FORMAT_QUERY != 0;
    if flags & !(WAVE_FORMAT_QUERY | CALLBACK_TYPE) != 0 {
        return Err(unsupported(API, "WAVE_ALLOWSYNC・WAVE_MAPPED・WAVE_FORMAT_DIRECT の指定"));
    }
    // 調べる順は Windows 実機と同じ: 出力先の NULL、装置の番号、形式。
    if !query && out == 0 {
        return Ok(Reply::Return(MMSYSERR_INVALPARAM));
    }
    // 装置が無ければ、どの番号も WAVE_MAPPER も無い装置 (Windows 実機: 音の装置の無い CI)。
    if win.winmm.speakers == Speakers::None || (device != WAVE_MAPPER && device != 0) {
        return Ok(Reply::Return(MMSYSERR_BADDEVICEID));
    }
    let pcm = match format(win, env, API, format_addr)? {
        Ok(pcm) => pcm,
        Err(code) => return Ok(Reply::Return(code)),
    };
    if query {
        return Ok(Reply::Return(MMSYSERR_NOERROR));
    }
    let notify = notify(win, API, flags & CALLBACK_TYPE, callback, instance)?;
    let handle = win.winmm.take_handle().ok_or(End::Limit(Resource::Objects))?;
    let wake = or_limit(env.kernel.create_object(win.process, SignalSpec::new(SignalMode::Consume, 1)))?.map_err(End::Limit)?;
    let gate = win.wave_service_gate();
    let id = win.spawn(env, Va::new(gate), handle, SERVICE_STACK, crate::win::TlsReason::ThreadAttach)?.map_err(End::Limit)?;
    let service = win.records.get(&id).and_then(|record| record.thread).ok_or(state("通知のスレッドが無い"))?;
    if !write_word(win, env, out, handle)? {
        return Err(unsupported(API, "書けない HWAVEOUT の出力先"));
    }
    win.winmm.services.insert(service, handle);
    win.winmm.waves.insert(handle, Wave { device: Device::new(pcm), notify, service, wake, calls: Default::default(), closed: false });
    env.outputs.push(Output::Sound(Sound::Open { stream: SoundStream(handle), format: SoundFormat { rate: pcm.rate(), channels: pcm.channels(), bits: pcm.bits() } }));
    announce(win, env, handle, WOM_OPEN)
}

/// 開いた・閉じたの通知 (呼んだスレッドで、関数から戻る前に届ける)。
fn announce(win: &mut Windows, env: &mut Env<'_>, handle: u32, message: u32) -> Result<Reply, End> {
    let notify = win.winmm.waves.get(&handle).map(|wave| wave.notify).ok_or(state("装置が無い"))?;
    match notify {
        Notify::Function { proc_addr, instance } => {
            let args = [handle, message, instance, 0, 0].map(Arg::Value).to_vec();
            Ok(Reply::Call(Callback { target: proc_addr, args, then: Then::Value(MMSYSERR_NOERROR) }))
        }
        Notify::Nothing | Notify::Event(_) | Notify::Window(_) => {
            deliver(win, env, handle, notify, message, 0)?;
            Ok(Reply::Return(MMSYSERR_NOERROR))
        }
    }
}

/// イベントとウィンドウへの通知を届ける (手続きの通知は呼ぶ側が扱う)。
fn deliver(win: &mut Windows, env: &mut Env<'_>, handle: u32, notify: Notify, message: u32, param: u32) -> Result<(), End> {
    match notify {
        Notify::Nothing | Notify::Function { .. } => Ok(()),
        Notify::Event(object) => {
            env.kernel.signal(object, SignalOp::Set(1))?;
            Ok(())
        }
        Notify::Window(hwnd) => {
            let Some(owner) = win.user.window(hwnd.0).map(|window| window.thread) else { return Ok(()) };
            let time = millis(env.kernel.now());
            crate::win::user::msg::post(win, env, owner, Message { hwnd: hwnd.0, message, wparam: handle, lparam: param, time, pt: win.user.desktop.cursor })
        }
    }
}

/// 装置を今まで進め、鳴らした音をホストへ渡し、返ったバッファに印を付けて通知する。
/// 手続きの通知は通知のスレッドの列へ積み、そのスレッドを起こす。
fn settle(win: &mut Windows, env: &mut Env<'_>, handle: u32) -> Result<Settled, End> {
    let now = env.kernel.now();
    let wave = win.winmm.waves.get_mut(&handle).ok_or(state("装置が無い"))?;
    let (progress, settled) = wave.device.advance(now);
    let (notify, wake) = (wave.notify, wave.wake);
    for (data, len) in progress.played {
        let mut bytes = vec![0u8; host_len(len)];
        // ゲストがバッファを外していれば、鳴らす音は無音とみなさずに実行を止める。
        if env.mem(win.process, |mem| mem.read(Va::new(data), &mut bytes))?.is_err() {
            return Err(unsupported("waveOutWrite", "鳴らす前に読めなくなったバッファ"));
        }
        env.outputs.push(Output::Sound(Sound::Play { stream: SoundStream(handle), at: now, bytes }));
    }
    for header in progress.done {
        mark_done(win, env, header)?;
        if let Notify::Function { .. } = notify {
            win.winmm.waves.get_mut(&handle).ok_or(state("装置が無い"))?.calls.push_back((WOM_DONE, header));
            env.kernel.signal(wake, SignalOp::Set(1))?;
        } else {
            deliver(win, env, handle, notify, WOM_DONE, header)?;
        }
    }
    Ok(settled)
}

/// 返ったバッファの dwFlags: WHDR_DONE を立て、WHDR_INQUEUE を下ろす。
fn mark_done(win: &Windows, env: &mut Env<'_>, header: u32) -> Result<(), End> {
    let at = header.wrapping_add(FLAGS_AT);
    let flags = read_words::<1>(win, env, at)?.ok_or(unsupported("waveOutWrite", "返す前に読めなくなった WAVEHDR"))?;
    let [flags] = flags;
    if !write_word(win, env, at, (flags | WHDR_DONE) & !WHDR_INQUEUE)? {
        return Err(unsupported("waveOutWrite", "返す前に読めなくなった WAVEHDR"));
    }
    Ok(())
}

/// 開いている装置。無ければ MMSYSERR_INVALHANDLE を返す。
fn wave_of(win: &Windows, handle: u32) -> Result<(), Reply> {
    match win.winmm.waves.get(&handle) {
        Some(wave) if !wave.closed => Ok(()),
        Some(_) | None => Err(Reply::Return(MMSYSERR_INVALHANDLE)),
    }
}

/// 通知のスレッドを起こす。
fn wake(win: &Windows, env: &mut Env<'_>, handle: u32) -> Result<(), End> {
    let wake = win.winmm.waves.get(&handle).map(|wave| wave.wake).ok_or(state("装置が無い"))?;
    env.kernel.signal(wake, SignalOp::Set(1))?;
    Ok(())
}

fn wave_out_close(win: &mut Windows, env: &mut Env<'_>, _: At, [handle]: [u32; 1]) -> Result<Reply, End> {
    if let Err(reply) = wave_of(win, handle) {
        return Ok(reply);
    }
    settle(win, env, handle)?;
    let wave = win.winmm.waves.get_mut(&handle).ok_or(state("装置が無い"))?;
    if wave.device.busy() {
        return Ok(Reply::Return(WAVERR_STILLPLAYING));
    }
    wave.closed = true;
    env.outputs.push(Output::Sound(Sound::Close { stream: SoundStream(handle) }));
    wake(win, env, handle)?;
    announce(win, env, handle, WOM_CLOSE)
}

/// WAVEHDR の (lpData, dwBufferLength, dwFlags, dwLoops)。
fn header(win: &Windows, env: &mut Env<'_>, api: &'static str, addr: u32, size: u32) -> Result<[u32; 4], End> {
    if size < WAVEHDR_LEN {
        return Err(unsupported(api, "WAVEHDR より小さい大きさ"));
    }
    let words = read_words::<6>(win, env, addr)?.ok_or(unsupported(api, "読めない WAVEHDR"))?;
    let [data, len, _, _, flags, loops] = words;
    Ok([data, len, flags, loops])
}

fn set_flags(win: &Windows, env: &mut Env<'_>, api: &'static str, addr: u32, flags: u32) -> Result<(), End> {
    if write_word(win, env, addr.wrapping_add(FLAGS_AT), flags)? { Ok(()) } else { Err(unsupported(api, "書けない WAVEHDR")) }
}

fn wave_out_prepare_header(win: &mut Windows, env: &mut Env<'_>, _: At, [handle, addr, size]: [u32; 3]) -> Result<Reply, End> {
    const API: &str = "waveOutPrepareHeader";
    if let Err(reply) = wave_of(win, handle) {
        return Ok(reply);
    }
    let [_, _, flags, _] = header(win, env, API, addr, size)?;
    set_flags(win, env, API, addr, flags | WHDR_PREPARED)?;
    Ok(Reply::Return(MMSYSERR_NOERROR))
}

fn wave_out_unprepare_header(win: &mut Windows, env: &mut Env<'_>, _: At, [handle, addr, size]: [u32; 3]) -> Result<Reply, End> {
    const API: &str = "waveOutUnprepareHeader";
    if let Err(reply) = wave_of(win, handle) {
        return Ok(reply);
    }
    settle(win, env, handle)?;
    let [_, _, flags, _] = header(win, env, API, addr, size)?;
    let queued = win.winmm.waves.get(&handle).is_some_and(|wave| wave.device.queued(addr));
    if queued {
        return Ok(Reply::Return(WAVERR_STILLPLAYING));
    }
    set_flags(win, env, API, addr, flags & !WHDR_PREPARED)?;
    Ok(Reply::Return(MMSYSERR_NOERROR))
}

fn wave_out_write(win: &mut Windows, env: &mut Env<'_>, _: At, [handle, addr, size]: [u32; 3]) -> Result<Reply, End> {
    const API: &str = "waveOutWrite";
    if let Err(reply) = wave_of(win, handle) {
        return Ok(reply);
    }
    let [data, len, flags, _] = header(win, env, API, addr, size)?;
    if flags & WHDR_PREPARED == 0 {
        return Ok(Reply::Return(WAVERR_UNPREPARED));
    }
    if flags & (WHDR_BEGINLOOP | WHDR_ENDLOOP) != 0 {
        return Err(unsupported(API, "WHDR_BEGINLOOP・WHDR_ENDLOOP (繰り返し)"));
    }
    let settled = settle(win, env, handle)?;
    let wave = win.winmm.waves.get_mut(&handle).ok_or(state("装置が無い"))?;
    if wave.device.queued(addr) {
        return Err(unsupported(API, "列にあるバッファをもう一度送る"));
    }
    let block = u32::from(wave.device.pcm().block());
    if !len.is_multiple_of(block) {
        return Err(unsupported(API, "フレームの倍数でない長さ"));
    }
    set_flags(win, env, API, addr, (flags | WHDR_INQUEUE) & !WHDR_DONE)?;
    win.winmm.waves.get_mut(&handle).ok_or(state("装置が無い"))?.device.write(addr, data, len, settled);
    wake(win, env, handle)?;
    Ok(Reply::Return(MMSYSERR_NOERROR))
}

/// 一時停止・再開・リセットの共通の形。
fn control(win: &mut Windows, env: &mut Env<'_>, handle: u32, change: fn(&mut Device, Settled) -> Vec<u32>) -> Result<Reply, End> {
    if let Err(reply) = wave_of(win, handle) {
        return Ok(reply);
    }
    let settled = settle(win, env, handle)?;
    let wave = win.winmm.waves.get_mut(&handle).ok_or(state("装置が無い"))?;
    let done = change(&mut wave.device, settled);
    let notify = wave.notify;
    for header in done {
        mark_done(win, env, header)?;
        if let Notify::Function { .. } = notify {
            win.winmm.waves.get_mut(&handle).ok_or(state("装置が無い"))?.calls.push_back((WOM_DONE, header));
        } else {
            deliver(win, env, handle, notify, WOM_DONE, header)?;
        }
    }
    wake(win, env, handle)?;
    Ok(Reply::Return(MMSYSERR_NOERROR))
}

fn wave_out_pause(win: &mut Windows, env: &mut Env<'_>, _: At, [handle]: [u32; 1]) -> Result<Reply, End> {
    control(win, env, handle, |device, settled| {
        device.pause(settled);
        Vec::new()
    })
}

fn wave_out_restart(win: &mut Windows, env: &mut Env<'_>, _: At, [handle]: [u32; 1]) -> Result<Reply, End> {
    control(win, env, handle, |device, settled| {
        device.restart(settled.at());
        Vec::new()
    })
}

fn wave_out_reset(win: &mut Windows, env: &mut Env<'_>, _: At, [handle]: [u32; 1]) -> Result<Reply, End> {
    control(win, env, handle, |device, _| device.reset())
}

fn wave_out_get_position(win: &mut Windows, env: &mut Env<'_>, _: At, [handle, time, size]: [u32; 3]) -> Result<Reply, End> {
    const API: &str = "waveOutGetPosition";
    if let Err(reply) = wave_of(win, handle) {
        return Ok(reply);
    }
    if size < MMTIME_LEN {
        return Err(unsupported(API, "MMTIME より小さい大きさ"));
    }
    let [kind] = read_words::<1>(win, env, time)?.ok_or(unsupported(API, "読めない MMTIME"))?;
    let now = env.kernel.now();
    let wave = win.winmm.waves.get(&handle).ok_or(state("装置が無い"))?;
    let bytes = wave.device.position(now);
    // TIME_MS は、Windows 実機では wType を TIME_BYTES に書き換えてバイト数で答える
    // (guest/audio.golden の position.ms)。
    let (kind, value) = match kind {
        TIME_BYTES | TIME_MS => (TIME_BYTES, bytes),
        TIME_SAMPLES => (TIME_SAMPLES, bytes.checked_div(u64::from(wave.device.pcm().block())).ok_or(state("フレームの大きさが 0"))?),
        _ => return Err(unsupported(API, "TIME_MS・TIME_BYTES・TIME_SAMPLES 以外の単位")),
    };
    if !write_word(win, env, time, kind)? {
        return Err(unsupported(API, "書けない MMTIME"));
    }
    // DWORD に収まらない位置は 2^32 で回る。
    let low = u32::try_from(value & 0xFFFF_FFFF).map_err(|_| state("下の 32 ビット"))?;
    if !write_word(win, env, time.wrapping_add(4), low)? {
        return Err(unsupported(API, "書けない MMTIME"));
    }
    Ok(Reply::Return(MMSYSERR_NOERROR))
}

/// 通知のスレッドの一回分: 装置を進めて通知し、手続きの通知があれば呼び、無ければ次の知らせか
/// 次のバッファの返る時刻まで待つ。閉じた装置なら、スレッドを終える。
pub(crate) fn service(win: &mut Windows, env: &mut Env<'_>, thread: ThreadId) -> Result<Reply, End> {
    let handle = *win.winmm.services.get(&thread).ok_or(state("装置の無い通知のスレッド"))?;
    for _ in 0..RETRIES {
        let wave = win.winmm.waves.get(&handle).ok_or(state("装置が無い"))?;
        if !wave.closed {
            settle(win, env, handle)?;
        }
        let wave = win.winmm.waves.get_mut(&handle).ok_or(state("装置が無い"))?;
        if let (Some((message, param)), Notify::Function { proc_addr, instance }) = (wave.calls.front().copied(), wave.notify) {
            wave.calls.pop_front();
            let args = [handle, message, instance, param, 0].map(Arg::Value).to_vec();
            return Ok(Reply::Call(Callback { target: proc_addr, args, then: Then::Wave }));
        }
        if wave.closed {
            let wave = win.winmm.waves.remove(&handle).ok_or(state("装置が無い"))?;
            win.winmm.services.remove(&thread);
            env.kernel.release_object(win.process, wave.wake)?;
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
