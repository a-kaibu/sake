//! IDirectSoundBuffer の方法 — 実機の規則は guest/dsound.golden。
//!
//! - 初期の状態は 0、位置は 0/0
//! - Lock は範囲を確かめ、折り返すと二つに分ける。範囲の外・あふれ・大きさ 0 は E_INVALIDARG
//! - 音量は 0 から -10000、パンは ±10000 — 外は E_INVALIDARG
//! - 周波数は 100 から 200000、0 は元に戻す (freq-after=44100)
//! - 再生は状態のビット 1、ループは 4。止めても位置は戻らない (pos-after-stop-zero=0)

mod playing;
use self::playing::{sync_playback};
pub(super) use self::playing::{play, stop, set_current_position};
mod locking;
use self::locking::coop_level;
pub(super) use self::locking::{primary_access, lock_buffer, unlock};
mod controls;
pub(super) use self::controls::{get_volume, set_volume, get_pan, set_pan, get_frequency, set_frequency};
use sake::guest::Va;
use sake::win::args::{ComObject, DataLength};
use crate::cases::DsoundCase;
use sake::win::ole32::com::IID_IUNKNOWN;
use super::wave::{Verdict, Wave};
use sake_dsound_core::caps::caps_flags;
use super::api::{DSERR_ALLOCATED, DS_OK, DSERR_INVALIDCALL, E_INVALIDARG, E_NOINTERFACE, IID_IDIRECTSOUNDBUFFER, IID_IDIRECTSOUNDBUFFER8, IID_IDIRECTSOUNDNOTIFY, describes_buffer, dobject, dobject_mut, dnew_object, dread, dretain, dwrite};
use super::{Kind, Version};

/// DSBCAPS_LOCDEFER。
const DSBCAPS_LOCDEFER: u32 = 0x4_0000;
use sake::end::End;
use sake::win::ctx::Ctx;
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

/// Initialize — 実機: 引数が揃っていれば作成済みなので DSERR_ALREADYINITIALIZED。
/// 装置か記述が NULL なら E_INVALIDARG (dsound.golden の buf-init-*)。
///
/// # 契約
/// - 拒む: バッファでない DirectSound のオブジェクトなら `End`
/// - 後: 装置か記述が NULL か、記述がバッファを作れないものなら E_INVALIDARG、他は DSERR_ALREADYINITIALIZED @test(sake::guests dsoundrandom::the_default_host_matches_windows) @test(sake::dsound dsound::the_dsound_scenario_matches_windows)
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
/// - 失敗: 変えうる ctx — 読む途中で止まる。バッファの形式は変えない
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
