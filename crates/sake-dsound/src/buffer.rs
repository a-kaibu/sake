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
use sake::win::step::ended;
use sake_dsound_core::access::primary_access;
use sake_dsound_core::buffer::coop_level;
pub(super) use self::locking::{lock_buffer, unlock};
mod controls;
pub(super) use self::controls::set_frequency;
mod view;
pub(super) use self::view::buffers;
use sake::guest::Va;
use sake::win::args::ComObject;
use crate::cases::DsoundCase;
use sake::win::ole32::com::IID_IUNKNOWN;
use super::wave::Verdict;
use super::api::{DSERR_ALLOCATED, DS_OK, DSERR_INVALIDCALL, E_INVALIDARG, E_NOINTERFACE, IID_IDIRECTSOUNDBUFFER, IID_IDIRECTSOUNDBUFFER8, IID_IDIRECTSOUNDNOTIFY, describes_buffer, dobject, dobject_mut, dnew_object, dread, dretain, dwrite};
use super::{Kind, Version};

/// DSBCAPS_LOCDEFER。
const DSBCAPS_LOCDEFER: u32 = 0x4_0000;
use sake::end::End;
use sake::win::ctx::Ctx;
use super::Dsound;
use sake::win::api::unsupported;
use sake::win::{Env, Reply};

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
    let given = super::wave::read(ctx, API, wfx.get())?;
    let verdict = super::wave::verdict(given.head());
    match verdict {
        Verdict::Direct | Verdict::Crowded | Verdict::Narrowed | Verdict::Foreign => {}
        Verdict::Invalid => return Ok(Reply::Return(E_INVALIDARG)),
        Verdict::Unmeasured => return Err(unsupported(API, DsoundCase::UnmeasuredFormat)),
    }
    let answer = primary_access(coop_level(&ctx.dll().objects, device).map_err(|halt| ended(API, halt))?).ok_or(unsupported(API, DsoundCase::PrimaryAtWriteLevel))?.set_format;
    if answer != DS_OK {
        return Ok(Reply::Return(answer));
    }
    if verdict == Verdict::Crowded {
        return Ok(Reply::Return(DSERR_ALLOCATED));
    }
    buffer_mut(ctx, API, this.0)?.wave = given.kept();
    Ok(Reply::Return(DS_OK))
}
