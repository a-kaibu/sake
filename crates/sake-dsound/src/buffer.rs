//! IDirectSoundBuffer の方法 — 実機の規則は guest/dsound.golden。
//!
//! - 初期の状態は 0、位置は 0/0
//! - Lock は範囲を確かめ、折り返すと二つに分ける。範囲の外・あふれ・大きさ 0 は E_INVALIDARG
//! - 音量は 0 から -10000、パンは ±10000 — 外は E_INVALIDARG
//! - 周波数は 100 から 200000、0 は元に戻す (freq-after=44100)
//! - 再生は状態のビット 1、ループは 4。止めても位置は戻らない (pos-after-stop-zero=0)

mod view;
pub(super) use self::view::buffers;
use crate::cases::DsoundCase;
use sake::win::ole32::com::IID_IUNKNOWN;
use super::api::{DS_OK, E_NOINTERFACE, IID_IDIRECTSOUNDBUFFER, IID_IDIRECTSOUNDBUFFER8, IID_IDIRECTSOUNDNOTIFY, dobject, dobject_mut, dnew_object, dread, dretain, dwrite};
use super::{Kind, Version};

use sake::end::End;
use sake::win::ctx::Ctx;
use super::Dsound;
use sake::win::api::unsupported;
use sake::win::Reply;

const API: &str = "IDirectSoundBuffer";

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

