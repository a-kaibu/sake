//! IDirectSoundBuffer の方法 — 実機の規則は guest/dsound.golden。
//!
//! - 初期の状態は 0、位置は 0/0
//! - Lock は範囲を確かめ、折り返すと二つに分ける。範囲の外・あふれ・大きさ 0 は E_INVALIDARG
//! - 音量は 0 から -10000、パンは ±10000 — 外は E_INVALIDARG
//! - 周波数は 100 から 200000、0 は元に戻す (freq-after=44100)
//! - 再生は状態のビット 1、ループは 4。止めても位置は戻らない (pos-after-stop-zero=0)

use sake_dsound_core::clock;
use sake::guest::Va;
use sake::win::args::{ComObject, DataLength, Flags, Number, Offset, Reserved};
use crate::cases::DsoundCase;
use sake::win::ole32::com::IID_IUNKNOWN;
use super::wave::{Verdict, Wave};
use super::version::{Control, caps_flags, controllable};
use super::api::{DSERR_ALLOCATED, DSERR_CONTROLUNAVAIL, DS_OK, DSERR_INVALIDCALL, DSERR_PRIOLEVELNEEDED, E_INVALIDARG, E_NOINTERFACE, IID_IDIRECTSOUNDBUFFER, IID_IDIRECTSOUNDBUFFER8, IID_IDIRECTSOUNDNOTIFY, describes_buffer, dobject, dobject_mut, dnew_object, dread, dretain, dwrite};
use super::{Kind, Play, Version, playback};

/// DSBCAPS_LOCDEFER。
const DSBCAPS_LOCDEFER: u32 = 0x4_0000;
use sake_dsound_core::{gain, lock, play};
use sake::end::End;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use super::Dsound;
use sake::win::api::unsupported;
use sake::win::{Env, Reply, state};

const API: &str = "IDirectSoundBuffer";

/// バッファの状態。バッファでなければ扱わない使い方。
fn buffer<'a>(ctx: &'a Ctx<'_, '_, Dsound>, api: &'static str, this: u32) -> Result<&'a super::Buffer, End> {
    let target = super::api::resolve_buffer(ctx, api, this)?;
    let Kind::Buffer(buffer) = dobject(ctx, api, target)? else { return Err(unsupported(api, DsoundCase::NotSoundBuffer)) };
    Ok(buffer)
}

/// そのバッファの状態を書き換えられる形で返す (自らは変えない)。
#[flux_rs::spec(fn(&mut Ctx<Dsound>, &str, u32) -> Result<&mut super::Buffer, End>)]
fn buffer_mut<'a>(ctx: &'a mut Ctx<'_, '_, Dsound>, api: &'static str, this: u32) -> Result<&'a mut super::Buffer, End> {
    let target = super::api::resolve_buffer(ctx, api, this)?;
    let Kind::Buffer(buffer) = dobject_mut(ctx, api, target)? else { return Err(unsupported(api, DsoundCase::NotSoundBuffer)) };
    Ok(buffer.as_mut())
}

/// バッファの状態と、ゲストのメモリの入口を同時に借りる (ホストへ出力を知らせるため)。
#[flux_rs::spec(fn(&mut Ctx<Dsound>, &str, u32) -> Result<(&mut super::Buffer, &mut Env), End>)]
fn buffer_env<'a, 'e>(ctx: &'a mut Ctx<'_, 'e, Dsound>, api: &'static str, this: u32) -> Result<(&'a mut super::Buffer, &'a mut Env<'e>), End> {
    let target = super::api::resolve_buffer(ctx, api, this)?;
    let (dsound, _, env) = ctx.parts();
    let Some(Kind::Buffer(buffer)) = dsound.objects.get_mut(&target).map(|object| &mut object.kind) else { return Err(unsupported(api, DsoundCase::NotSoundBuffer)) };
    Ok((buffer.as_mut(), env))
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
#[flux_rs::spec(fn(&mut Ctx<Dsound>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn get_caps(ctx: &mut Ctx<'_, '_, Dsound>, (this, caps): (ComObject, Va)) -> Result<Reply, End> {
    let buffer = buffer(ctx, API, this.0)?;
    let mut bytes = [0u8; 20];
    bytes[0..4].copy_from_slice(&20u32.to_le_bytes());
    bytes[4..8].copy_from_slice(&caps_flags(buffer.flags).to_le_bytes());
    bytes[8..12].copy_from_slice(&buffer.bytes.get().to_le_bytes());
    dwrite(ctx, API, caps.get(), &bytes)?;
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
#[flux_rs::spec(fn(&mut Ctx<Dsound>, (ComObject, Va, Va)) -> Result<Reply, End>)]
pub(super) fn get_current_position(ctx: &mut Ctx<'_, '_, Dsound>, (this, play, write): (ComObject, Va, Va)) -> Result<Reply, End> {
    let now = ctx.now();
    let buffer = buffer(ctx, API, this.0)?;
    let (pos, write_pos) = (buffer.seen_position(now), buffer.write_position(now));
    // 一次バッファの位置は、書き込みの協調レベルより下では答えない。
    if let Some(device) = buffer.primary
        && let Some(access) = primary_access(coop_level(ctx, API, device)?)
    {
        return Ok(Reply::Return(access.lock));
    }
    if play.get() != 0 {
        dwrite(ctx, API, play.get(), &pos.to_le_bytes())?;
    }
    if write.get() != 0 {
        dwrite(ctx, API, write.get(), &write_pos.to_le_bytes())?;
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
#[flux_rs::spec(fn(&mut Ctx<Dsound>, (ComObject, Va, DataLength, Va)) -> Result<Reply, End>)]
pub(super) fn get_format(ctx: &mut Ctx<'_, '_, Dsound>, (this, wfx, size, written): (ComObject, Va, DataLength, Va)) -> Result<Reply, End> {
    let buffer = buffer(ctx, API, this.0)?;
    let format = buffer.wave.bytes();
    let needed = u32::try_from(format.len()).map_err(|_| state("音の形式の長さ"))?;
    if wfx.get() != 0 {
        if size.0 < needed {
            return Ok(Reply::Return(E_INVALIDARG));
        }
        dwrite(ctx, API, wfx.get(), &format)?;
    }
    if written.get() != 0 {
        dwrite(ctx, API, written.get(), &needed.to_le_bytes())?;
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
#[flux_rs::spec(fn(&mut Ctx<Dsound>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn get_status(ctx: &mut Ctx<'_, '_, Dsound>, (this, status): (ComObject, Va)) -> Result<Reply, End> {
    let now = ctx.now();
    let buffer = buffer(ctx, API, this.0)?;
    let mut value = 0u32;
    if buffer.is_playing(now) {
        value |= 1;
        if buffer.is_looping() {
            value |= 4;
        }
    }
    dwrite(ctx, API, status.get(), &value.to_le_bytes())?;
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
#[flux_rs::spec(fn(&mut Ctx<Dsound>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn get_volume(ctx: &mut Ctx<'_, '_, Dsound>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    read_control(ctx, (this.0, out.get()), Control::Volume)
}

/// SetVolume — 実機: 0 から -10000。正も -10000 より下も E_INVALIDARG (dsound.golden)。一次バッファは
/// [`gain::primary_volume`] の段へ丸めて覚える (dsoundrandom.golden)。
///
/// # 契約
/// - 拒む: バッファでない DirectSound のオブジェクトなら `End`
/// - 後: 音量が 0 から -10000 なら覚えて DS_OK、外は E_INVALIDARG @test(sake::dsound dsound::the_dsound_scenario_matches_windows)。制御の旗の無いバッファは変えずに DSERR_CONTROLUNAVAIL @test(sake::guests dsdup8::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 既に鳴った音を渡す途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dsound>, (ComObject, Number)) -> Result<Reply, End>)]
pub(super) fn set_volume(ctx: &mut Ctx<'_, '_, Dsound>, (this, volume): (ComObject, Number)) -> Result<Reply, End> {
    set_level(ctx, this.0, Level::Volume, volume.0)
}

/// バッファの符号つきの水準 — 音量 (0 から -10000) とパン (±10000)。
#[derive(Clone, Copy)]
enum Level {
    Volume,
    Pan,
}

/// 水準を変える。実機は範囲の外を E_INVALIDARG で断る (dsound.golden)。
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
    match level {
        Level::Volume if buffer.primary.is_some() => buffer.volume = gain::primary_volume(value),
        Level::Volume => buffer.volume = value,
        Level::Pan => buffer.pan = value,
    }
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
#[flux_rs::spec(fn(&mut Ctx<Dsound>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn get_pan(ctx: &mut Ctx<'_, '_, Dsound>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    read_control(ctx, (this.0, out.get()), Control::Pan)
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
#[flux_rs::spec(fn(&mut Ctx<Dsound>, (ComObject, Number)) -> Result<Reply, End>)]
pub(super) fn set_pan(ctx: &mut Ctx<'_, '_, Dsound>, (this, pan): (ComObject, Number)) -> Result<Reply, End> {
    set_level(ctx, this.0, Level::Pan, pan.0)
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
#[flux_rs::spec(fn(&mut Ctx<Dsound>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn get_frequency(ctx: &mut Ctx<'_, '_, Dsound>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    read_control(ctx, (this.0, out.get()), Control::Frequency)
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
#[flux_rs::spec(fn(&mut Ctx<Dsound>, (ComObject, Number)) -> Result<Reply, End>)]
pub(super) fn set_frequency(ctx: &mut Ctx<'_, '_, Dsound>, (this, freq): (ComObject, Number)) -> Result<Reply, End> {
    if freq.0 != 0 && !(100..=200_000).contains(&freq.0) {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    if !controllable(buffer(ctx, API, this.0)?.flags, Control::Frequency) {
        return Ok(Reply::Return(DSERR_CONTROLUNAVAIL));
    }
    let target = super::api::resolve_buffer(ctx, API, this.0)?;
    let now = ctx.now();
    sync_playback(ctx, target)?;
    {
        let (buffer, env) = buffer_env(ctx, API, this.0)?;
        let rate = if freq.0 == 0 { buffer.wave.rate } else { freq.0 };
        if rate == buffer.frequency() {
            buffer.freq = freq.0;
        } else {
            let current = buffer.position(now);
            if let Some(play) = buffer.playing.as_mut() {
                play.base = current;
                play.anchor = now;
            }
            buffer.pos = current;
            playback::close(buffer, env, target);
            buffer.freq = freq.0;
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
/// - 拒む: NULL の出力先 (一次バッファでは測っていない)、[`primary_access`] の拒む協調レベル、書けない出力先なら `End`
/// - 後: 四つの出力を 0 にして、[`lock::mode`] の受けない旗は E_INVALIDARG、他は [`primary_access`] の答え @test(sake::guests dsoundrandom::the_default_host_matches_windows) @test(sake::guests dsprimary::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 出力を書く途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを書くだけ)
#[flux_rs::spec(fn(&mut Ctx<Dsound>, u32, [u32; 4], u32) -> Result<Reply, End>)]
fn lock_primary(ctx: &mut Ctx<'_, '_, Dsound>, device: u32, targets: [u32; 4], flags: u32) -> Result<Reply, End> {
    if targets.contains(&0) {
        return Err(unsupported(API, DsoundCase::LockPrimaryBuffer));
    }
    let answer = match lock::mode(flags) {
        Some(_) => primary_access(coop_level(ctx, API, device)?).ok_or(unsupported(API, DsoundCase::LockPrimaryBuffer))?.lock,
        None => E_INVALIDARG,
    };
    for out in targets {
        dwrite(ctx, API, out, &[0; 4])?;
    }
    Ok(Reply::Return(answer))
}

/// Lock — 実機: 出力先と旗と範囲を確かめ、折り返すと二つに分ける (guest/dslock.golden、dsound.golden の lockw-b1=640・b2=1360)。
///
/// # 契約
/// - 拒む: バッファでない DirectSound のオブジェクト、書けない出力先、[`primary_access`] の拒む協調レベルの一次バッファ、一次バッファへの NULL の出力先なら `End`
/// - 後: 一次バッファは範囲を見ずに四つの出力を 0 にして [`primary_access`] の答え @test(sake::guests dsprimary::the_default_host_matches_windows)。二次バッファは [`lock::outs`] の出力先に 0 を書き、出力先の組・旗・範囲の誤りと錠の重なりは E_INVALIDARG ([`refuse_lock`])。DSBLOCK_FROMWRITECURSOR は書き込み位置から、DSBLOCK_ENTIREBUFFER は全体の長さ。他は、折り返すときは二つの部分の番地と長さを書いて DS_OK。二つめの出力先が NULL なら一つめの部分だけを書く @test(sake::dsound dsound::the_dsound_scenario_matches_windows) @test(sake::guests dslock::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 再生した分を渡した後に書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dsound>, (ComObject, Offset, DataLength, Va, Va, Va, Va, Flags)) -> Result<Reply, End>)]
pub(super) fn lock_buffer(ctx: &mut Ctx<'_, '_, Dsound>, (this, offset, bytes, p1, b1, p2, b2, flags): (ComObject, Offset, DataLength, Va, Va, Va, Va, Flags)) -> Result<Reply, End> {
    let now = ctx.now();
    let locked = buffer(ctx, API, this.0)?;
    let (size, primary, memory, cursor) = (locked.bytes.get(), locked.primary, locked.memory, locked.write_position(now));
    let targets = [p1, b1, p2, b2].map(Va::get);
    if let Some(device) = primary {
        return lock_primary(ctx, device, targets, flags.0);
    }
    let outs = lock::outs(targets.map(|out| out != 0));
    for (out, zeroed) in targets.into_iter().zip(outs.zeroed) {
        if zeroed {
            dwrite(ctx, API, out, &[0; 4])?;
        }
    }
    let Some(mode) = lock::mode(flags.0).filter(|_| outs.complete) else { return Ok(Reply::Return(E_INVALIDARG)) };
    let start = if mode.from_cursor { cursor } else { offset.0 };
    let length = if mode.entire { size } else { bytes.0 };
    let Some((first_len, second_len)) = lock::split(size, start, length) else { return refuse_lock(ctx, mode) };
    let (base, _len) = memory.ok_or(state("二次バッファのデータが無い"))?;
    // 複製元・複製先のどちらで書き換えても、既に消費した音は変えない。
    let pending: Vec<_> = ctx.dll().objects.iter().filter_map(|(&addr, object)| {
        let Kind::Buffer(other) = &object.kind else { return None };
        (other.memory == memory && other.output.is_some()).then_some(addr)
    }).collect();
    for addr in pending {
        playback::advance(ctx, addr)?;
    }
    // 折り返した二つは別々の錠: 二つめが重なって断られても、一つめは錠されたまま残る。
    for range in [lock::Held { at: start, len: first_len }, lock::Held { at: 0, len: second_len }] {
        if range.len == 0 {
            continue;
        }
        let others = held_elsewhere(ctx, memory, this.0);
        if !buffer_mut(ctx, API, this.0)?.hold(&others, range) {
            return refuse_lock(ctx, mode);
        }
    }
    if mode.from_cursor {
        ctx.dll_mut().cursor_locked = true;
    }
    let second = if second_len == 0 { 0 } else { base };
    for (out, value) in targets.into_iter().zip([clock::Memory(base).address(start), first_len, second, second_len]) {
        if out != 0 {
            dwrite(ctx, API, out, &value.to_le_bytes())?;
        }
    }
    Ok(Reply::Return(DS_OK))
}

/// `memory` を分け合う他のバッファ (複製元と複製先) が錠している範囲。
#[flux_rs::spec(fn(&Ctx<Dsound>, Option<(u32, u32)>, u32) -> Vec<lock::Held>)]
fn held_elsewhere(ctx: &Ctx<'_, '_, Dsound>, memory: Option<(u32, u32)>, this: u32) -> Vec<lock::Held> {
    let mut others = Vec::new();
    for (&addr, object) in &ctx.dll().objects {
        if addr != this {
            others.extend_from_slice(object.kind.held_on(memory));
        }
    }
    others
}

/// 断る錠の答え。書き込み位置からの錠は、まだ一度も成功していなければ最後のエラーも変える。
#[flux_rs::spec(fn(&mut Ctx<Dsound>, lock::Mode) -> Result<Reply, End>)]
fn refuse_lock(ctx: &mut Ctx<'_, '_, Dsound>, mode: lock::Mode) -> Result<Reply, End> {
    if mode.from_cursor && !ctx.dll().cursor_locked {
        return ctx.fail(WinError::SXS_KEY_NOT_FOUND, E_INVALIDARG);
    }
    Ok(Reply::Return(E_INVALIDARG))
}

/// Unlock — 指した先頭の錠を外す。長さは見ない。
///
/// # 契約
/// - 拒む: バッファでない DirectSound のオブジェクトと、[`lock::release`] の測っていない組なら `End`
/// - 後: 一次バッファは DS_OK。二次バッファは [`lock::release`] の答え @test(sake::guests dsoundrandom::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dsound>, (ComObject, Va, DataLength, Va, DataLength)) -> Result<Reply, End>)]
pub(super) fn unlock(ctx: &mut Ctx<'_, '_, Dsound>, (this, p1, _b1, p2, _b2): (ComObject, Va, DataLength, Va, DataLength)) -> Result<Reply, End> {
    let unlocked = buffer(ctx, API, this.0)?;
    if unlocked.primary.is_some() {
        return Ok(Reply::Return(DS_OK));
    }
    let (base, _len) = unlocked.memory.ok_or(state("二次バッファのデータが無い"))?;
    let [first, second] = [p1, p2].map(|at| (at.get() != 0).then_some(clock::Memory(base).offset(at.get())));
    match buffer_mut(ctx, API, this.0)?.release(first, second) {
        lock::Release::Done => Ok(Reply::Return(DS_OK)),
        lock::Release::Refused => Ok(Reply::Return(E_INVALIDARG)),
        lock::Release::Unmeasured => Err(unsupported(API, DsoundCase::UnmeasuredUnlock)),
    }
}

/// 再生の起点を変える直前に出力と通知を同じ時刻まで進める。
#[flux_rs::spec(fn(&mut Ctx<Dsound>, u32) -> Result<(), End>)]
fn sync_playback(ctx: &mut Ctx<'_, '_, Dsound>, target: u32) -> Result<(), End> {
    playback::advance(ctx, target)?;
    super::notify::scan(ctx, target)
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
#[flux_rs::spec(fn(&mut Ctx<Dsound>, (ComObject, Reserved, Number, Flags)) -> Result<Reply, End>)]
pub(super) fn play(ctx: &mut Ctx<'_, '_, Dsound>, (this, reserved, priority, flags): (ComObject, Reserved, Number, Flags)) -> Result<Reply, End> {
    let now = ctx.now();
    let target = super::api::resolve_buffer(ctx, API, this.0)?;
    let played = buffer(ctx, API, this.0)?;
    let kind = if played.primary.is_some() {
        play::Buffer::Primary
    } else if played.flags & DSBCAPS_LOCDEFER != 0 {
        play::Buffer::Deferred
    } else {
        play::Buffer::Plain
    };
    let looping = match play::looping(kind, reserved.0, priority.0, flags.0) {
        Ok(looping) => looping,
        Err(play::Refusal::InvalidArgument) => return Ok(Reply::Return(E_INVALIDARG)),
        Err(play::Refusal::InvalidCall) => return Ok(Reply::Return(DSERR_INVALIDCALL)),
        Err(play::Refusal::Unmeasured) => return Err(unsupported(API, DsoundCase::DeferredPlayFlags)),
    };
    sync_playback(ctx, target)?;
    let (buffer, env) = buffer_env(ctx, API, this.0)?;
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
#[flux_rs::spec(fn(&mut Ctx<Dsound>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn stop(ctx: &mut Ctx<'_, '_, Dsound>, (this,): (ComObject,)) -> Result<Reply, End> {
    let now = ctx.now();
    let target = super::api::resolve_buffer(ctx, API, this.0)?;
    sync_playback(ctx, target)?;
    let was_playing;
    {
        let (buffer, env) = buffer_env(ctx, API, this.0)?;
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
#[flux_rs::spec(fn(&mut Ctx<Dsound>, (ComObject, Offset)) -> Result<Reply, End>)]
pub(super) fn set_current_position(ctx: &mut Ctx<'_, '_, Dsound>, (this, pos): (ComObject, Offset)) -> Result<Reply, End> {
    let now = ctx.now();
    let target = super::api::resolve_buffer(ctx, API, this.0)?;
    let asked = buffer(ctx, API, this.0)?;
    if asked.primary.is_some() {
        return Ok(Reply::Return(DSERR_INVALIDCALL));
    }
    if pos.0 >= asked.bytes.get() {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    let pos = sake_dsound_core::frame::start(pos.0, asked.wave.align);
    sync_playback(ctx, target)?;
    let before = buffer(ctx, API, target)?.position(now);
    {
        let buffer = buffer_mut(ctx, API, this.0)?;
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
/// - 後: 装置か記述が NULL か、記述がバッファを作れないものなら E_INVALIDARG、他は DSERR_ALREADYINITIALIZED @test(sake::guests dsoundrandom::the_default_host_matches_windows) @test(sake::dsound dsound::the_dsound_scenario_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dsound>, (ComObject, ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn initialize(ctx: &mut Ctx<'_, '_, Dsound>, (this, ds, desc): (ComObject, ComObject, Va)) -> Result<Reply, End> {
    let _ = buffer(ctx, API, this.0)?;
    if ds.0 == 0 || desc.get() == 0 || !describes_buffer(ctx, API, desc.get())? {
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
#[flux_rs::spec(fn(&mut Ctx<Dsound>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn restore(ctx: &mut Ctx<'_, '_, Dsound>, (this,): (ComObject,)) -> Result<Reply, End> {
    let _ = buffer(ctx, API, this.0)?;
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
#[flux_rs::spec(fn(&mut Ctx<Dsound>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn set_format(ctx: &mut Ctx<'_, '_, Dsound>, (this, wfx): (ComObject, Va)) -> Result<Reply, End> {
    if wfx.get() == 0 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    let Some(device) = buffer(ctx, API, this.0)?.primary else {
        return Ok(Reply::Return(DSERR_INVALIDCALL));
    };
    let given = Wave::read(ctx, API, wfx.get())?;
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
    buffer_mut(ctx, API, this.0)?.wave = given.kept();
    Ok(Reply::Return(DS_OK))
}
