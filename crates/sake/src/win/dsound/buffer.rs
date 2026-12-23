//! IDirectSoundBuffer の方法 — 実機の規則は guest/dsound.golden。
//!
//! - 初期の状態は 0、位置は 0/0
//! - Lock は範囲を確かめ、折り返すと二つに分ける。範囲の外・あふれ・大きさ 0 は E_INVALIDARG
//! - 音量は 0 から -10000、パンは ±10000 — 外は E_INVALIDARG
//! - 周波数は 100 から 200000、0 は元に戻す (freq-after=44100)
//! - 再生は状態のビット 1、ループは 4。止めても位置は戻らない (pos-after-stop-zero=0)

use crate::win::cases::DsoundCase;
use crate::win::ole32::com::IID_IUNKNOWN;
use super::wave::{Verdict, Wave};
use super::version::{Control, caps_flags, controllable};
use super::api::{DSERR_ALLOCATED, DSERR_CONTROLUNAVAIL, DS_OK, DSERR_INVALIDCALL, DSERR_PRIOLEVELNEEDED, E_INVALIDARG, E_NOINTERFACE, IID_IDIRECTSOUNDBUFFER, IID_IDIRECTSOUNDBUFFER8, IID_IDIRECTSOUNDNOTIFY, dobject, dobject_mut, dnew_object, dread, dretain, dwrite};
use super::{Kind, Play, Version, lock, playback};
use crate::end::End;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use super::Dsound;
use crate::win::api::unsupported;
use crate::win::{Env, Reply, state};

const API: &str = "IDirectSoundBuffer";

/// バッファの状態。バッファでなければ扱わない使い方。
///
/// # 契約
/// - 拒む: DirectSound のオブジェクトでないか、バッファでなければ `End`
/// - 後: そのバッファの状態
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&Ctx<Dsound>, &str, u32) -> Result<&super::Buffer, End>)]
fn buffer<'a>(ctx: &'a Ctx<'_, '_, Dsound>, api: &'static str, this: u32) -> Result<&'a super::Buffer, End> {
    let target = super::api::resolve_buffer(ctx, api, this)?;
    let Kind::Buffer(buffer) = dobject(ctx, api, target)? else { return Err(unsupported(api, DsoundCase::NotSoundBuffer)) };
    Ok(buffer)
}

/// # 契約
/// - 拒む: DirectSound のオブジェクトでないか、バッファでなければ `End`
/// - 後: そのバッファの状態を書き換えられる形で返す (自らは変えない)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Dsound>, &str, u32) -> Result<&mut super::Buffer, End>)]
fn buffer_mut<'a>(ctx: &'a mut Ctx<'_, '_, Dsound>, api: &'static str, this: u32) -> Result<&'a mut super::Buffer, End> {
    let target = super::api::resolve_buffer(ctx, api, this)?;
    let Kind::Buffer(buffer) = dobject_mut(ctx, api, target)? else { return Err(unsupported(api, DsoundCase::NotSoundBuffer)) };
    Ok(buffer)
}

/// バッファの状態と、ゲストのメモリの入口を同時に借りる (ホストへ出力を知らせるため)。
///
/// # 契約
/// - 拒む: バッファでない DirectSound のオブジェクトなら `End`
/// - 後: 本体のバッファと入口 (自らは変えない)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Dsound>, &str, u32) -> Result<(&mut super::Buffer, &mut Env), End>)]
fn buffer_env<'a, 'e>(ctx: &'a mut Ctx<'_, 'e, Dsound>, api: &'static str, this: u32) -> Result<(&'a mut super::Buffer, &'a mut Env<'e>), End> {
    let target = super::api::resolve_buffer(ctx, api, this)?;
    let (dsound, _, env) = ctx.parts();
    let Some(Kind::Buffer(buffer)) = dsound.objects.get_mut(&target).map(|object| &mut object.kind) else { return Err(unsupported(api, DsoundCase::NotSoundBuffer)) };
    Ok((buffer, env))
}

/// バッファの QueryInterface — 実機: 自身は同じポインタ、IUnknown は別のポインタ、
/// notify・他は E_NOINTERFACE (dsound.golden の buf-qi-*)。8 の装置の二次バッファは IDirectSoundBuffer8 も
/// 同じポインタ (dsound8.golden の second-qi-dsb8-same)。
///
/// # 契約
/// - 拒む: 読めない IID・書けない出力先、8 の装置の一次バッファや facade への IDirectSoundBuffer8 の照会 (Windows で測っていない) なら `End`
/// - 後: 実機の行列通りに出力先を埋めて返す @test(sake::guests dsound8::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 参照を増やすか facade を作るか書く途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Dsound>, u32, u32, u32) -> Result<Reply, End>)]
pub(super) fn query_interface_buffer(ctx: &mut Ctx<'_, '_, Dsound>, this: u32, iid: u32, out: u32) -> Result<Reply, End> {
    let wanted = dread(ctx, API, iid, 16)?;
    let shape = match dobject(ctx, API, this)? {
        Kind::Buffer(buffer) => Some((buffer.version == Version::Eight, buffer.primary.is_some())),
        Kind::Device(_) | Kind::DeviceUnknown { .. } | Kind::BufferUnknown { .. } | Kind::Notify { .. } | Kind::NotifyUnknown { .. } => None,
    };
    if let Some((eight, primary)) = shape {
        if wanted == IID_IDIRECTSOUNDBUFFER8 && eight && primary {
            return Err(unsupported(API, DsoundCase::PrimaryBuffer8Query));
        }
        if wanted == IID_IDIRECTSOUNDBUFFER || (wanted == IID_IDIRECTSOUNDBUFFER8 && eight) {
            dretain(ctx, API, this)?;
            dwrite(ctx, API, out, &this.to_le_bytes())?;
            return Ok(Reply::Return(DS_OK));
        }
        if wanted == IID_IUNKNOWN {
            let addr = dnew_object(ctx, &super::vtables::IDIRECTSOUNDBUFFER_UNKNOWN, Kind::BufferUnknown { buffer: this })?;
            dwrite(ctx, API, out, &addr.to_le_bytes())?;
            return Ok(Reply::Return(DS_OK));
        }
        if wanted == IID_IDIRECTSOUNDNOTIFY && matches!(dobject(ctx, API, this)?, Kind::Buffer(buffer) if buffer.flags & 0x100 != 0) {
            let cached = match dobject(ctx, API, this)? {
                Kind::Buffer(buffer) => buffer.notify_object,
                Kind::Device(_) | Kind::DeviceUnknown { .. } | Kind::BufferUnknown { .. } | Kind::Notify { .. } | Kind::NotifyUnknown { .. } => None,
            };
            let addr = if let Some(cached) = cached {
                dretain(ctx, API, cached)?;
                cached
            } else {
                let addr = dnew_object(ctx, &super::vtables::IDIRECTSOUNDNOTIFY, Kind::Notify { buffer: this })?;
                let Kind::Buffer(buffer) = dobject_mut(ctx, API, this)? else { return Err(unsupported(API, DsoundCase::NotSoundBuffer)) };
                buffer.notify_object = Some(addr);
                buffer.notify_hold = true;
                addr
            };
            dwrite(ctx, API, out, &addr.to_le_bytes())?;
            return Ok(Reply::Return(DS_OK));
        }
    } else if let Kind::BufferUnknown { buffer: target } = dobject(ctx, API, this)? {
        let target = *target;
        if wanted == IID_IDIRECTSOUNDBUFFER8 {
            return Err(unsupported(API, DsoundCase::UnmeasuredFacadeQuery));
        }
        if wanted == IID_IUNKNOWN {
            dretain(ctx, API, this)?;
            dwrite(ctx, API, out, &this.to_le_bytes())?;
            return Ok(Reply::Return(DS_OK));
        }
        if wanted == IID_IDIRECTSOUNDBUFFER {
            dretain(ctx, API, target)?;
            dwrite(ctx, API, out, &target.to_le_bytes())?;
            return Ok(Reply::Return(DS_OK));
        }
    }
    dwrite(ctx, API, out, &0u32.to_le_bytes())?;
    Ok(Reply::Return(E_NOINTERFACE))
}

/// GetCaps — 実機: flags は作ったときの制御から [`caps_flags`] で決まる、
/// bytes はバッファの大きさ (dsound.golden の buf-caps-flags=0xe8・buf-caps-bytes)。
///
/// # 契約
/// - 拒む: バッファでない DirectSound のオブジェクトか、書けない出力先なら `End`
/// - 後: 実機のバッファの能力 ([`caps_flags`] の flags と大きさ) を書いて DS_OK @test(sake::dsound dsound::the_dsound_scenario_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dsound>, (u32, u32)) -> Result<Reply, End>)]
pub(super) fn get_caps(ctx: &mut Ctx<'_, '_, Dsound>, (this, caps): (u32, u32)) -> Result<Reply, End> {
    let buffer = buffer(ctx, API, this)?;
    let mut bytes = [0u8; 20];
    bytes[0..4].copy_from_slice(&20u32.to_le_bytes());
    bytes[4..8].copy_from_slice(&caps_flags(buffer.flags).to_le_bytes());
    bytes[8..12].copy_from_slice(&buffer.bytes.get().to_le_bytes());
    dwrite(ctx, API, caps, &bytes)?;
    Ok(Reply::Return(DS_OK))
}

/// GetCurrentPosition — 再生位置と書き込み位置。再生位置は時計で進み、書き込み位置は
/// 再生中なら再生位置に一秒の 1/100 の余地を足したもの。止まっていれば再生位置と同じ。
///
/// # 契約
/// - 拒む: バッファでない DirectSound のオブジェクトか、書けない出力先なら `End`
/// - 後: 再生位置を書く。write は再生中なら少し先、止まっていれば同じ位置 @test(sake::dsound dsound::the_dsound_scenario_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dsound>, (u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn get_current_position(ctx: &mut Ctx<'_, '_, Dsound>, (this, play, write): (u32, u32, u32)) -> Result<Reply, End> {
    let now = ctx.now();
    let buffer = buffer(ctx, API, this)?;
    let pos = buffer.seen_position(now);
    let spare = u32::try_from(buffer.bytes_per_second() / 100).unwrap_or(u32::MAX);
    let write_pos = if buffer.is_playing(now) {
        pos.saturating_add(spare).checked_rem(buffer.bytes.get().max(1)).unwrap_or(0)
    } else {
        pos
    };
    if play != 0 {
        dwrite(ctx, API, play, &pos.to_le_bytes())?;
    }
    if write != 0 {
        dwrite(ctx, API, write, &write_pos.to_le_bytes())?;
    }
    Ok(Reply::Return(DS_OK))
}

/// GetFormat — 作ったときの形式を写す (dsound.golden の buf-fmt-*)。
///
/// # 契約
/// - 拒む: バッファでない DirectSound のオブジェクトか、書けない出力先なら `End`
/// - 後: 今の形式の全てのバイトを `wfx` に、その数を `written` に書いて DS_OK (NULL の出力には書かない)。`size` が足りなければ何も書かずに E_INVALIDARG @test(sake::guests dsformat::the_default_host_matches_windows) @test(sake::dsound dsound::the_dsound_scenario_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dsound>, (u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn get_format(ctx: &mut Ctx<'_, '_, Dsound>, (this, wfx, size, written): (u32, u32, u32, u32)) -> Result<Reply, End> {
    let buffer = buffer(ctx, API, this)?;
    let format = buffer.wave.bytes();
    let needed = u32::try_from(format.len()).map_err(|_| state("音の形式の長さ"))?;
    if wfx != 0 {
        if size < needed {
            return Ok(Reply::Return(E_INVALIDARG));
        }
        dwrite(ctx, API, wfx, &format)?;
    }
    if written != 0 {
        dwrite(ctx, API, written, &needed.to_le_bytes())?;
    }
    Ok(Reply::Return(DS_OK))
}

/// GetStatus — 再生 1・ループ 4。ループでなければ終わりに着くと消える。
///
/// # 契約
/// - 拒む: バッファでない DirectSound のオブジェクトか、書けない出力先なら `End`
/// - 後: 再生 1・ループ 4 の状態を書いて DS_OK @test(sake::dsound dsound::the_dsound_scenario_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dsound>, (u32, u32)) -> Result<Reply, End>)]
pub(super) fn get_status(ctx: &mut Ctx<'_, '_, Dsound>, (this, status): (u32, u32)) -> Result<Reply, End> {
    let now = ctx.now();
    let buffer = buffer(ctx, API, this)?;
    let mut value = 0u32;
    if buffer.is_playing(now) {
        value |= 1;
        if buffer.is_looping() {
            value |= 4;
        }
    }
    dwrite(ctx, API, status, &value.to_le_bytes())?;
    Ok(Reply::Return(DS_OK))
}

/// 制御 `control` の今の値を `out` に書く。
///
/// # 契約
/// - 拒む: バッファでない DirectSound のオブジェクトか、書けない出力先なら `End`
/// - 後: 出力先が NULL なら E_INVALIDARG、制御の旗が無ければ触れずに DSERR_CONTROLUNAVAIL、他は値を書いて DS_OK @test(sake::guests dsdup8::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dsound>, (u32, u32), Control) -> Result<Reply, End>)]
fn read_control(ctx: &mut Ctx<'_, '_, Dsound>, (this, out): (u32, u32), control: Control) -> Result<Reply, End> {
    let buffer = buffer(ctx, API, this)?;
    if out == 0 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    if !controllable(buffer.flags, control) {
        return Ok(Reply::Return(DSERR_CONTROLUNAVAIL));
    }
    let value = match control {
        Control::Volume => buffer.volume.to_le_bytes(),
        Control::Pan => buffer.pan.to_le_bytes(),
        Control::Frequency => buffer.frequency().to_le_bytes(),
    };
    dwrite(ctx, API, out, &value)?;
    Ok(Reply::Return(DS_OK))
}

/// GetVolume — 音量 (100 分の 1 デシベル)。
///
/// # 契約
/// - 拒む: バッファでない DirectSound のオブジェクトか、書けない出力先なら `End`
/// - 後: 音量を書いて DS_OK、出力先が NULL なら E_INVALIDARG @test(sake::dsound dsound::the_dsound_scenario_matches_windows)。制御の旗の無いバッファは出力に触れずに DSERR_CONTROLUNAVAIL @test(sake::guests dsdup8::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dsound>, (u32, u32)) -> Result<Reply, End>)]
pub(super) fn get_volume(ctx: &mut Ctx<'_, '_, Dsound>, (this, out): (u32, u32)) -> Result<Reply, End> {
    read_control(ctx, (this, out), Control::Volume)
}

/// SetVolume — 実機: 0 から -10000。正も -10000 より下も E_INVALIDARG (dsound.golden)。
///
/// # 契約
/// - 拒む: バッファでない DirectSound のオブジェクトなら `End`
/// - 後: 音量が 0 から -10000 なら覚えて DS_OK、外は E_INVALIDARG @test(sake::dsound dsound::the_dsound_scenario_matches_windows)。制御の旗の無いバッファは変えずに DSERR_CONTROLUNAVAIL @test(sake::guests dsdup8::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 既に鳴った音を渡す途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dsound>, (u32, u32)) -> Result<Reply, End>)]
pub(super) fn set_volume(ctx: &mut Ctx<'_, '_, Dsound>, (this, volume): (u32, u32)) -> Result<Reply, End> {
    set_level(ctx, this, Level::Volume, volume)
}

/// バッファの符号つきの水準 — 音量 (0 から -10000) とパン (±10000)。
#[derive(Clone, Copy)]
enum Level {
    Volume,
    Pan,
}

/// 水準を変える。実機は範囲の外を E_INVALIDARG で断る (dsound.golden)。
///
/// # 契約
/// - 拒む: バッファでない DirectSound のオブジェクトなら `End`
/// - 後: 範囲の外は E_INVALIDARG、制御の旗が無ければ DSERR_CONTROLUNAVAIL で変えない。他は、それまでに鳴った音を渡してから覚えて DS_OK
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 既に鳴った音を渡す途中で止まる
///
/// 篩型で絞らない: ゲストの値はどの値でも (範囲を確かめて覚えるだけ)
#[flux_rs::spec(fn(&mut Ctx<Dsound>, u32, Level, u32) -> Result<Reply, End>)]
fn set_level(ctx: &mut Ctx<'_, '_, Dsound>, this: u32, level: Level, value: u32) -> Result<Reply, End> {
    let value = i32::from_le_bytes(value.to_le_bytes());
    let (range, control) = match level {
        Level::Volume => (-10000..=0, Control::Volume),
        Level::Pan => (-10000..=10000, Control::Pan),
    };
    if !range.contains(&value) {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    if !controllable(buffer(ctx, API, this)?.flags, control) {
        return Ok(Reply::Return(DSERR_CONTROLUNAVAIL));
    }
    playback::advance(ctx, super::api::resolve_buffer(ctx, API, this)?)?;
    let buffer = buffer_mut(ctx, API, this)?;
    *match level {
        Level::Volume => &mut buffer.volume,
        Level::Pan => &mut buffer.pan,
    } = value;
    Ok(Reply::Return(DS_OK))
}

/// GetPan — パン。
///
/// # 契約
/// - 拒む: バッファでない DirectSound のオブジェクトか、書けない出力先なら `End`
/// - 後: パンを書いて DS_OK、出力先が NULL なら E_INVALIDARG @test(sake::dsound dsound::the_dsound_scenario_matches_windows)。制御の旗の無いバッファは出力に触れずに DSERR_CONTROLUNAVAIL @test(sake::guests dsdup8::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dsound>, (u32, u32)) -> Result<Reply, End>)]
pub(super) fn get_pan(ctx: &mut Ctx<'_, '_, Dsound>, (this, out): (u32, u32)) -> Result<Reply, End> {
    read_control(ctx, (this, out), Control::Pan)
}

/// SetPan — 実機: ±10000 の内。外は E_INVALIDARG (dsound.golden の setpan-over)。
///
/// # 契約
/// - 拒む: バッファでない DirectSound のオブジェクトなら `End`
/// - 後: パンが ±10000 なら覚えて DS_OK、外は E_INVALIDARG @test(sake::dsound dsound::the_dsound_scenario_matches_windows)。制御の旗の無いバッファは変えずに DSERR_CONTROLUNAVAIL @test(sake::guests dsdup8::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 既に鳴った音を渡す途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dsound>, (u32, u32)) -> Result<Reply, End>)]
pub(super) fn set_pan(ctx: &mut Ctx<'_, '_, Dsound>, (this, pan): (u32, u32)) -> Result<Reply, End> {
    set_level(ctx, this, Level::Pan, pan)
}

/// GetFrequency — 実機: 0 のときは元の rate を返す (dsound.golden の freq-after)。
///
/// # 契約
/// - 拒む: バッファでない DirectSound のオブジェクトか、書けない出力先なら `End`
/// - 後: 再生の周波数 (0 なら元の rate) を書いて DS_OK、出力先が NULL なら E_INVALIDARG @test(sake::dsound dsound::the_dsound_scenario_matches_windows)。制御の旗の無いバッファ (一次バッファは持てない) は出力に触れずに DSERR_CONTROLUNAVAIL @test(sake::guests dsdesc::the_default_host_matches_windows) @test(sake::guests dsdup8::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dsound>, (u32, u32)) -> Result<Reply, End>)]
pub(super) fn get_frequency(ctx: &mut Ctx<'_, '_, Dsound>, (this, out): (u32, u32)) -> Result<Reply, End> {
    read_control(ctx, (this, out), Control::Frequency)
}

/// SetFrequency — 実機: 100 から 200000、0 は元に戻す。下も上も外は E_INVALIDARG (dsound.golden)。
///
/// # 契約
/// - 拒む: バッファでない DirectSound のオブジェクトなら `End`
/// - 後: 周波数が 100 から 200000 か 0 なら覚えて DS_OK、外は E_INVALIDARG @test(sake::dsound dsound::the_dsound_scenario_matches_windows)。制御の旗の無いバッファは変えずに DSERR_CONTROLUNAVAIL @test(sake::guests dsdup8::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 周波数を変えた後で通知のスレッドの合図に失敗することがある
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dsound>, (u32, u32)) -> Result<Reply, End>)]
pub(super) fn set_frequency(ctx: &mut Ctx<'_, '_, Dsound>, (this, freq): (u32, u32)) -> Result<Reply, End> {
    if freq != 0 && !(100..=200_000).contains(&freq) {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    if !controllable(buffer(ctx, API, this)?.flags, Control::Frequency) {
        return Ok(Reply::Return(DSERR_CONTROLUNAVAIL));
    }
    let target = super::api::resolve_buffer(ctx, API, this)?;
    let now = ctx.now();
    sync_playback(ctx, target)?;
    {
        let (buffer, env) = buffer_env(ctx, API, this)?;
        let rate = if freq == 0 { buffer.wave.rate } else { freq };
        if rate == buffer.frequency() {
            buffer.freq = freq;
        } else {
            let current = buffer.position(now);
            if let Some(play) = buffer.playing.as_mut() {
                play.base = current;
                play.anchor = now;
            }
            buffer.pos = current;
            playback::close(buffer, env, target);
            buffer.freq = freq;
            playback::open(buffer, env, target)?;
        }
    }
    super::notify::poke_service(ctx, target)?;
    Ok(Reply::Return(DS_OK))
}

/// 協調レベルごとの、一次バッファの SetFormat と Lock の答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct PrimaryAccess {
    /// SetFormat の答え (DS_OK なら形式を覚える)。
    pub(super) set_format: u32,
    /// Lock の答え。
    pub(super) lock: u32,
}

/// 協調レベル `level` (0 は据えていない) の装置の一次バッファの答え。
///
/// # 契約
/// - 拒む: 4 (DSSCL_WRITEPRIMARY) 以上は `None` (測っていない)
/// - 後: SetFormat は 0 と 1 (DSSCL_NORMAL) なら DSERR_PRIOLEVELNEEDED、2 と 3 なら DS_OK。Lock はどれも DSERR_PRIOLEVELNEEDED @kani(dsound_primary_access) @test(sake::guests dsprimary::the_default_host_matches_windows)
///
/// 篩型で絞らない: レベルはどの値でも (比べるだけ)
#[flux_rs::spec(fn(u32) -> Option<PrimaryAccess>)]
pub(super) const fn primary_access(level: u32) -> Option<PrimaryAccess> {
    match level {
        0 | 1 => Some(PrimaryAccess { set_format: DSERR_PRIOLEVELNEEDED, lock: DSERR_PRIOLEVELNEEDED }),
        2 | 3 => Some(PrimaryAccess { set_format: DS_OK, lock: DSERR_PRIOLEVELNEEDED }),
        _ => None,
    }
}

/// 一次バッファを作った装置 `device` の協調レベル。
///
/// # 契約
/// - 拒む: 装置を既に手放していれば `End` (手放した後の一次バッファは測っていない)
/// - 後: 今の協調レベル (0 は据えていない) @test(sake::guests dsprimary::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&Ctx<Dsound>, &str, u32) -> Result<u32, End>)]
fn coop_level(ctx: &Ctx<'_, '_, Dsound>, api: &'static str, device: u32) -> Result<u32, End> {
    match ctx.dll().objects.get(&device).map(|object| &object.kind) {
        Some(Kind::Device(device)) => Ok(device.coop_level),
        Some(Kind::DeviceUnknown { .. } | Kind::Buffer(_) | Kind::BufferUnknown { .. } | Kind::Notify { .. } | Kind::NotifyUnknown { .. }) | None => {
            Err(unsupported(api, DsoundCase::PrimaryOutlivesDevice))
        }
    }
}

/// 装置 `device` の一次バッファの Lock。`targets` は四つの出力先。
///
/// # 契約
/// - 拒む: NULL の出力先と 0 でない旗 (一次バッファでは測っていない)、[`primary_access`] の拒む協調レベル、書けない出力先なら `End`
/// - 後: 四つの出力を 0 にして [`primary_access`] の答え @test(sake::guests dsprimary::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 出力を書く途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを書くだけ)
#[flux_rs::spec(fn(&mut Ctx<Dsound>, u32, [u32; 4], u32) -> Result<Reply, End>)]
fn lock_primary(ctx: &mut Ctx<'_, '_, Dsound>, device: u32, targets: [u32; 4], flags: u32) -> Result<Reply, End> {
    if flags != 0 || targets.contains(&0) {
        return Err(unsupported(API, DsoundCase::LockPrimaryBuffer));
    }
    let answer = primary_access(coop_level(ctx, API, device)?).ok_or(unsupported(API, DsoundCase::LockPrimaryBuffer))?.lock;
    for out in targets {
        dwrite(ctx, API, out, &[0; 4])?;
    }
    Ok(Reply::Return(answer))
}

/// Lock — 実機: 出力先と旗と範囲を確かめ、折り返すと二つに分ける (guest/dslock.golden、dsound.golden の lockw-b1=640・b2=1360)。
///
/// # 契約
/// - 拒む: バッファでない DirectSound のオブジェクト、書けない出力先、測っていない旗 ([`lock::flags`])、[`primary_access`] の拒む協調レベルの一次バッファ、一次バッファへの NULL の出力先か旗なら `End`
/// - 後: 一次バッファは範囲を見ずに四つの出力を 0 にして [`primary_access`] の答え @test(sake::guests dsprimary::the_default_host_matches_windows)。二次バッファは [`lock::outs`] の出力先に 0 を書き、出力先の組・旗・範囲の誤りは E_INVALIDARG (DSBLOCK_FROMWRITECURSOR は最後のエラーを ERROR_SXS_KEY_NOT_FOUND にする)。他は、折り返すときは二つの部分の番地と長さを書いて DS_OK。二つめの出力先が NULL なら一つめの部分だけを書く @test(sake::dsound dsound::the_dsound_scenario_matches_windows) @test(sake::guests dslock::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 再生した分を渡した後に書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dsound>, (u32, u32, u32, u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn lock_buffer(ctx: &mut Ctx<'_, '_, Dsound>, (this, offset, bytes, p1, b1, p2, b2, flags): (u32, u32, u32, u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    let now = ctx.now();
    let locked = buffer(ctx, API, this)?;
    let (size, primary, memory, playing) = (locked.bytes.get(), locked.primary, locked.memory, locked.is_playing(now));
    let targets = [p1, b1, p2, b2];
    if let Some(device) = primary {
        return lock_primary(ctx, device, targets, flags);
    }
    let outs = lock::outs(targets.map(|out| out != 0));
    for (out, zeroed) in targets.into_iter().zip(outs.zeroed) {
        if zeroed {
            dwrite(ctx, API, out, &[0; 4])?;
        }
    }
    if !outs.complete {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    match lock::flags(flags, playing) {
        lock::Flags::Range => {}
        lock::Flags::FromCursor => return ctx.fail(WinError::SXS_KEY_NOT_FOUND, E_INVALIDARG),
        lock::Flags::Invalid => return Ok(Reply::Return(E_INVALIDARG)),
        lock::Flags::Unmeasured => return Err(unsupported(API, DsoundCase::OtherLockFlags)),
    }
    let Some((first_len, second_len)) = lock::split(size, offset, bytes) else { return Ok(Reply::Return(E_INVALIDARG)) };
    let (base, _len) = memory.ok_or(state("二次バッファのデータが無い"))?;
    // 複製元・複製先のどちらで書き換えても、既に消費した音は変えない。
    let pending: Vec<_> = ctx.dll().objects.iter().filter_map(|(&addr, object)| {
        let Kind::Buffer(other) = &object.kind else { return None };
        (other.memory == memory && other.output.is_some()).then_some(addr)
    }).collect();
    for addr in pending {
        playback::advance(ctx, addr)?;
    }
    let second = if second_len == 0 { 0 } else { base };
    for (out, value) in targets.into_iter().zip([base.wrapping_add(offset), first_len, second, second_len]) {
        if out != 0 {
            dwrite(ctx, API, out, &value.to_le_bytes())?;
        }
    }
    Ok(Reply::Return(DS_OK))
}

/// Unlock — 実機は DS_OK (dsound.golden の unlock-hr)。
///
/// # 契約
/// - 拒む: バッファでない DirectSound のオブジェクトなら `End`
/// - 後: DS_OK @test(sake::dsound dsound::the_dsound_scenario_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dsound>, (u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn unlock(ctx: &mut Ctx<'_, '_, Dsound>, (this, _p1, _b1, _p2, _b2): (u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    buffer(ctx, API, this)?;
    Ok(Reply::Return(DS_OK))
}

/// 再生の起点を変える直前に出力と通知を同じ時刻まで進める。
///
/// # 契約
/// - 前: target はバッファの本体の番地
/// - 拒む: バッファの読み出しやイベントの合図に失敗すれば End
/// - 後: 現在までの音と越えた通知を処理した
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 出力や合図の途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Dsound>, u32) -> Result<(), End>)]
fn sync_playback(ctx: &mut Ctx<'_, '_, Dsound>, target: u32) -> Result<(), End> {
    playback::advance(ctx, target)?;
    super::notify::scan(ctx, target)
}

/// Play の引数が求める再生のループの有無。始めずに E_INVALIDARG を返すなら `None`。
///
/// # 契約
/// - 拒む: 0 でない `reserved` は `NonzeroPlayReserved`、DSBPLAY_LOOPING の他の旗は `OtherPlayFlags` @kani(dsound_play_looping)
/// - 後: 一次バッファのループしない再生は `None` @test(sake::guests dsprimary::the_default_host_matches_windows)。他は DSBPLAY_LOOPING が立つか @kani(dsound_play_looping)
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (ビットを見るだけ)
#[flux_rs::spec(fn(bool, u32, u32) -> Result<Option<bool>, DsoundCase>)]
pub(super) const fn play_looping(primary: bool, reserved: u32, flags: u32) -> Result<Option<bool>, DsoundCase> {
    if reserved != 0 {
        return Err(DsoundCase::NonzeroPlayReserved);
    }
    match (flags, primary) {
        (0, true) => Ok(None),
        (0, false) => Ok(Some(false)),
        (1, _) => Ok(Some(true)),
        (2.., _) => Err(DsoundCase::OtherPlayFlags),
    }
}

/// Play — 状態のビット 1 (ループなら 4 も)。位置は時計に錨を下ろして進む。
///
/// # 契約
/// - 拒む: バッファでない DirectSound のオブジェクトなら `End`
/// - 後: 一次バッファのループしない再生は E_INVALIDARG @test(sake::guests dsprimary::the_default_host_matches_windows)。他は再生の錨を現在時刻に据えて DS_OK。ループのビットを覚える @test(sake::dsound dsound::the_dsound_scenario_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 再生を始めた後で通知のスレッドの合図に失敗することがある
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dsound>, (u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn play(ctx: &mut Ctx<'_, '_, Dsound>, (this, reserved, _priority, flags): (u32, u32, u32, u32)) -> Result<Reply, End> {
    let now = ctx.now();
    let target = super::api::resolve_buffer(ctx, API, this)?;
    let primary = buffer(ctx, API, this)?.primary.is_some();
    let Some(looping) = play_looping(primary, reserved, flags).map_err(|case| unsupported(API, case))? else {
        return Ok(Reply::Return(E_INVALIDARG));
    };
    sync_playback(ctx, target)?;
    let (buffer, env) = buffer_env(ctx, API, this)?;
    if buffer.is_playing(now) {
        if looping == buffer.is_looping() {
            return Ok(Reply::Return(DS_OK));
        }
        buffer.pos = buffer.seen_position(now);
    } else if buffer.playing.is_some() {
        buffer.pos = 0;
    }
    buffer.notify_cursor = buffer.pos;
    buffer.notify_total = u64::from(buffer.pos);
    buffer.playing = Some(Play { anchor: now, base: buffer.pos, looping });
    playback::seek(buffer);
    playback::open(buffer, env, target)?;
    let output = buffer.output.is_some();
    super::notify::scan(ctx, target)?;
    if output {
        super::notify::wake_service(ctx, target)?;
    } else {
        super::notify::poke_service(ctx, target)?;
    }
    Ok(Reply::Return(DS_OK))
}

/// Stop — 実機: 止まっていても DS_OK (stop-stopped)。位置は戻らない (pos-after-stop-zero=0)。
///
/// # 契約
/// - 拒む: バッファでない DirectSound のオブジェクトなら `End`
/// - 後: 再生を止めて位置を保ち DS_OK。止まっていても DS_OK @test(sake::dsound dsound::the_dsound_scenario_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 再生を止めた後で通知のスレッドの合図に失敗することがある
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Dsound>, (u32,)) -> Result<Reply, End>)]
pub(super) fn stop(ctx: &mut Ctx<'_, '_, Dsound>, (this,): (u32,)) -> Result<Reply, End> {
    let now = ctx.now();
    let target = super::api::resolve_buffer(ctx, API, this)?;
    sync_playback(ctx, target)?;
    let was_playing;
    {
        let (buffer, env) = buffer_env(ctx, API, this)?;
        was_playing = buffer.is_playing(now);
        playback::close(buffer, env, target);
        if buffer.playing.is_some() {
            buffer.pos = buffer.seen_position(now);
            buffer.playing = None;
        }
    }
    if was_playing {
        super::notify::scan_stop(ctx, target)?;
    }
    super::notify::poke_service(ctx, target)?;
    Ok(Reply::Return(DS_OK))
}

/// SetCurrentPosition — 実機: 範囲の外は E_INVALIDARG (setpos-outside)。
///
/// # 契約
/// - 拒む: バッファでない DirectSound のオブジェクトなら `End`
/// - 後: 範囲の内なら位置を含むフレームの頭に据えて DS_OK、長さ以上は E_INVALIDARG @test(sake::dsound dsound::the_dsound_scenario_matches_windows) @test(sake::guests dsodd::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 位置を変えた後で通知のスレッドの合図に失敗することがある
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dsound>, (u32, u32)) -> Result<Reply, End>)]
pub(super) fn set_current_position(ctx: &mut Ctx<'_, '_, Dsound>, (this, pos): (u32, u32)) -> Result<Reply, End> {
    let now = ctx.now();
    let target = super::api::resolve_buffer(ctx, API, this)?;
    let asked = buffer(ctx, API, this)?;
    if pos >= asked.bytes.get() {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    let pos = super::frame::start(pos, asked.wave.align);
    sync_playback(ctx, target)?;
    let before = buffer(ctx, API, target)?.position(now);
    {
        let buffer = buffer_mut(ctx, API, this)?;
        if !buffer.is_playing(now) {
            buffer.playing = None;
        } else if let Some(play) = buffer.playing.as_mut() {
            play.base = pos;
            play.anchor = now;
        }
        buffer.pos = pos;
        playback::seek(buffer);
    }
    super::notify::scan_seek(ctx, target, before, pos)?;
    super::notify::poke_service(ctx, target)?;
    Ok(Reply::Return(DS_OK))
}


/// Initialize — 実機: 引数が揃っていれば作成済みなので DSERR_ALREADYINITIALIZED。
/// 装置か記述が NULL なら E_INVALIDARG (dsound.golden の buf-init-*)。
///
/// # 契約
/// - 拒む: バッファでない DirectSound のオブジェクトなら `End`
/// - 後: 装置か記述が NULL なら E_INVALIDARG、両方あれば DSERR_ALREADYINITIALIZED @test(sake::dsound dsound::the_dsound_scenario_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dsound>, (u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn initialize(ctx: &mut Ctx<'_, '_, Dsound>, (this, ds, desc): (u32, u32, u32)) -> Result<Reply, End> {
    let _ = buffer(ctx, API, this)?;
    if ds == 0 || desc == 0 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    Ok(Reply::Return(0x8878_0082))
}

/// Restore — 実機は lost でないバッファでも DS_OK (dsound.golden の buf-restore)。
///
/// # 契約
/// - 拒む: バッファでない DirectSound のオブジェクトなら `End`
/// - 後: DS_OK @test(sake::dsound dsound::the_dsound_scenario_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Dsound>, (u32,)) -> Result<Reply, End>)]
pub(super) fn restore(ctx: &mut Ctx<'_, '_, Dsound>, (this,): (u32,)) -> Result<Reply, End> {
    let _ = buffer(ctx, API, this)?;
    Ok(Reply::Return(DS_OK))
}

/// SetFormat — 実機: NULL は E_INVALIDARG。二次バッファでは DSERR_INVALIDCALL。
/// 一次バッファでは [`primary_access`] の答えで、DS_OK なら形式を覚える (dsound.golden の prim-setfmt)。
///
/// # 契約
/// - 拒む: バッファでない DirectSound のオブジェクト、読めない形式、測っていない組の形式、[`primary_access`] の拒む協調レベルなら `End`
/// - 後: NULL は E_INVALIDARG、二次は DSERR_INVALIDCALL。一次は協調レベルが 0 か 1 なら DSERR_PRIOLEVELNEEDED で何も変えず @test(sake::guests dsprimary::the_default_host_matches_windows)、2 か 3 なら形式を覚えて DS_OK。形式は [`super::wave`] の規則で、値の合わないものは協調レベルより先に E_INVALIDARG、WAVEFORMATEXTENSIBLE でない 3 チャンネル以上の PCM は DSERR_ALLOCATED @test(sake::guests dsformat::the_default_host_matches_windows) @test(sake::dsound dsound::the_dsound_scenario_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読む途中で止まる。バッファの形式は変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dsound>, (u32, u32)) -> Result<Reply, End>)]
pub(super) fn set_format(ctx: &mut Ctx<'_, '_, Dsound>, (this, wfx): (u32, u32)) -> Result<Reply, End> {
    if wfx == 0 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    let Some(device) = buffer(ctx, API, this)?.primary else {
        return Ok(Reply::Return(DSERR_INVALIDCALL));
    };
    let given = Wave::read(ctx, API, wfx)?;
    let verdict = super::wave::verdict(given.head());
    match verdict {
        Verdict::Direct | Verdict::Crowded | Verdict::Narrowed | Verdict::Foreign => {}
        Verdict::Invalid => return Ok(Reply::Return(E_INVALIDARG)),
        Verdict::Unmeasured => return Err(unsupported(API, DsoundCase::UnmeasuredFormat)),
    }
    let answer = primary_access(coop_level(ctx, API, device)?).ok_or(unsupported(API, DsoundCase::PrimaryAtWriteLevel))?.set_format;
    if answer != DS_OK {
        return Ok(Reply::Return(answer));
    }
    if verdict == Verdict::Crowded {
        return Ok(Reply::Return(DSERR_ALLOCATED));
    }
    buffer_mut(ctx, API, this)?.wave = given.kept();
    Ok(Reply::Return(DS_OK))
}
