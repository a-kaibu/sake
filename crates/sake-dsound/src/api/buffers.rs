//! 音のバッファを作り、複製する。

use sake::win::args::ComObject;
use crate::cases::DsoundCase;
use kome::Instant;
use sake_dsound_core::frame::FrameLen;
use sake_dsound_core::com::retain;
use sake_dsound_core::device::ready_device;
use sake_dsound_core::buffer::formats::{Primary, described, read_wave};
use sake_dsound_core::wave::{self, Wave};
use sake::win::step::{Guest, ended};
use sake_dsound_core::wave::Pcm;
use super::super::{Buffer, Kind, Object, Version};
use super::super::version::{Algorithm, Desc, DescShape, PRIMARYBUFFER, PrimaryFlags, Verdict, algorithm_of, buffer8, desc_shape, primary_flags, verdict};
use sake::end::End;
use sake::win::ctx::Ctx;
use super::super::Dsound;
use sake::guest::{PageLen, Va, host_len};
use sake::win::api::unsupported;
use sake::win::error::WinError;
use sake::win::ole32::com::CLASS_E_NOAGGREGATION;
use sake::win::{Reply, state};
use super::*;

/// 新規作成・複製ともに、再生と通知を持たない先頭位置のバッファ。
pub(super) const fn new_buffer(version: Version, flags: u32, bytes: FrameLen, wave: Wave, primary: Option<u32>, memory: Option<(u32, u32)>) -> Buffer {
    Buffer {
        version,
        primary,
        flags,
        bytes,
        wave,
        memory,
        volume: 0,
        pan: 0,
        freq: 0,
        playing: None,
        output: None,
        pos: 0,
        notifications: Vec::new(),
        notify_cursor: 0,
        notify_total: 0,
        notify_scan_time: Instant::from_nanos(0),
        notify_was_playing: false,
        notify_looping: false,
        notify_object: None,
        notify_hold: false,
        notify_service: None,
        held: Vec::new(),
    }
}

/// CreateSoundBuffer — 実機の行列 (dsound.golden):
/// - 一次: bytes 0・形式 NULL でだけ作れる。形式や大きさを足すと出力先に NULL を書いて E_INVALIDARG。旗は [`primary_flags`]
/// - 二次: 形式が要る・大きさ 0 は E_INVALIDARG・制御のフラグは通る
/// - 協調レベルを据えなくても作れる (csb-nocoop)
///
/// # 契約
/// - 拒む: DirectSound のオブジェクトでない、読めない記述か形式、測っていない記述の大きさか一次バッファの旗、測っていない組の形式、大きすぎるバッファ、書けない出力先なら `End`
/// - 後: 実機の行列どおり一次・二次バッファを作る。二次の長さはフレームの倍数に伸ばす @test(sake::guests dsodd::the_default_host_matches_windows)。形式は [`super::super::wave`] の規則で、値の合わないものは出力に触れずに E_INVALIDARG、二次の持てないものは出力に NULL を書いて E_INVALIDARG か E_NOTIMPL @test(sake::guests dsformat::the_default_host_matches_windows)。不正な組合せは出力に NULL を書いて E_INVALIDARG、受けない記述の大きさと一次バッファの旗は出力に触れずに E_INVALIDARG @test(sake::dsound dsound::the_dsound_scenario_matches_windows) @test(sake::guests dsdesc::the_default_host_matches_windows) @test(sake::guests dsdesc7::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dsound>, (ComObject, Va, Va, ComObject)) -> Result<Reply, End>)]
pub(crate) fn create_sound_buffer(ctx: &mut Ctx<'_, '_, Dsound>, (this, desc, out, outer): (ComObject, Va, Va, ComObject)) -> Result<Reply, End> {
    const API: &str = "IDirectSound::CreateSoundBuffer";
    let device = match ready_device(&mut ctx.dll_mut().objects, this.0).map_err(|halt| ended(API, halt))? {
        Ok(device) => device,
        Err(answer) => return Ok(Reply::Return(answer)),
    };
    if outer.0 != 0 {
        return Ok(Reply::Return(CLASS_E_NOAGGREGATION));
    }
    if out.get() == 0 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    let version = match dobject(ctx, API, device)? {
        Kind::Device(device) => device.version,
        Kind::DeviceUnknown { .. } | Kind::Buffer(_) | Kind::BufferUnknown { .. } | Kind::Notify { .. } | Kind::NotifyUnknown { .. } => return Err(unsupported(API, DsoundCase::NotDevice)),
    };
    let size = u32_at(&dread(ctx, API, desc.get(), 4)?, 0);
    let shape = match desc_shape(version, size) {
        Desc::Taken(shape) => shape,
        Desc::Refused => return Ok(Reply::Return(E_INVALIDARG)),
        Desc::Unmeasured => return Err(unsupported(API, DsoundCase::BufferDescSize)),
    };
    let algorithm = match shape {
        DescShape::Short => Algorithm::Default,
        DescShape::WithAlgorithm => algorithm_of(&dread(ctx, API, desc.wrapping_add(0x14).get(), 16)?.try_into().map_err(|_| state("guid3DAlgorithm の 16 バイト"))?),
    };
    let head = dread(ctx, API, desc.get(), 0x14)?;
    let flags = u32_at(&head, 4);
    match verdict(version, flags & DSBCAPS_CTRL3D != 0, algorithm) {
        Verdict::Accept => {}
        Verdict::Unmeasured => return Err(unsupported(API, DsoundCase::UnmeasuredAlgorithm)),
        Verdict::Invalid => {
            dwrite(ctx, API, out.get(), &0u32.to_le_bytes())?;
            return Ok(Reply::Return(E_INVALIDARG));
        }
    }
    let bytes = u32_at(&head, 8);
    let wfx = u32_at(&head, 16);
    let primary = flags & PRIMARYBUFFER != 0;
    if !described(Primary(primary), bytes, Va::new(wfx)) {
        dwrite(ctx, API, out.get(), &0u32.to_le_bytes())?;
        return Ok(Reply::Return(E_INVALIDARG));
    }
    if primary {
        match primary_flags(shape, flags) {
            PrimaryFlags::Made => {}
            PrimaryFlags::Refused => return Ok(Reply::Return(E_INVALIDARG)),
            PrimaryFlags::Unmeasured => return Err(unsupported(API, DsoundCase::PrimaryBufferFlags)),
        }
    }
    let wave = if primary {
        Wave::pcm(Pcm { rate: PRIMARY_RATE, channels: PRIMARY_CHANNELS, bits: PRIMARY_BITS })
    } else {
        let given = read(ctx, API, wfx)?;
        let refused = match wave::verdict(given.head()) {
            wave::Verdict::Direct => None,
            wave::Verdict::Invalid => return Ok(Reply::Return(E_INVALIDARG)),
            wave::Verdict::Crowded | wave::Verdict::Narrowed => Some(E_INVALIDARG),
            wave::Verdict::Foreign => Some(E_NOTIMPL),
            wave::Verdict::Unmeasured => return Err(unsupported(API, DsoundCase::UnmeasuredFormat)),
        };
        if let Some(answer) = refused {
            dwrite(ctx, API, out.get(), &0u32.to_le_bytes())?;
            return Ok(Reply::Return(answer));
        }
        given.kept()
    };
    // 装置の一次バッファは一つで、生きている間はもう一度作っても同じオブジェクトの参照が増える。
    if primary
        && let Some(&made) = ctx.dll().objects.iter().find_map(|(addr, object)| matches!(&object.kind, Kind::Buffer(buffer) if buffer.primary == Some(this.0)).then_some(addr))
    {
        retain(&mut ctx.dll_mut().objects, made).map_err(|halt| ended(API, halt))?;
        dwrite(ctx, API, out.get(), &made.to_le_bytes())?;
        return Ok(Reply::Return(DS_OK));
    }
    // データの確保 — 一次バッファは持たない
    let capacity = FrameLen::covering(if primary { PRIMARY_BYTES } else { bytes }, wave.align).ok_or(unsupported(API, DsoundCase::SoundBufferTooLarge))?;
    let memory = if primary {
        None
    } else {
        let reserved = PageLen::covering(capacity.get()).ok_or(unsupported(API, DsoundCase::SoundBufferTooLarge))?;
        let base = super::super::needs::allocate_sound(ctx, reserved)?;
        // 8 ビットの PCM の無音は 0x80 (guest/dsoundrandom.golden の lock の holds)。
        if wave.bits == 8 {
            dwrite(ctx, API, base.get(), &vec![0x80; host_len(capacity.get())])?;
        }
        Some((base.get(), capacity.get()))
    };
    let mut buffer = new_buffer(version, flags, capacity, wave, primary.then_some(device), memory);
    if primary
        && let Some(Object { kind: Kind::Device(owner), .. }) = ctx.dll_mut().objects.get_mut(&this.0)
        && let Some(kept) = owner.primary_kept.take()
    {
        buffer = Buffer { version, flags, notify_object: None, notify_hold: false, notify_service: None, ..*kept };
    }
    new_sound(ctx, API, out.get(), buffer)?;
    Ok(Reply::Return(DS_OK))
}

/// 新しいバッファのオブジェクトを作り、番地を `out` に書く。
///
/// # 契約
/// - 拒む: 書けない出力先か、メモリが足りなければ `End`
/// - 後: 版 8 の装置の二次バッファは IDirectSoundBuffer8、他は IDirectSoundBuffer の表 @test(sake::guests dsound8::the_default_host_matches_windows) @test(sake::guests dsdup8::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — オブジェクトを作った後で書けずに止まる
#[flux_rs::spec(fn(&mut Ctx<Dsound>, &str, u32, Buffer) -> Result<(), End>)]
pub(super) fn new_sound(ctx: &mut Ctx<'_, '_, Dsound>, api: &'static str, out: u32, buffer: Buffer) -> Result<(), End> {
    let table = if buffer8(buffer.version, buffer.primary.is_some()) { &super::super::vtables::IDIRECTSOUNDBUFFER8 } else { &super::super::vtables::IDIRECTSOUNDBUFFER };
    let addr = dnew_object(ctx, table, Kind::Buffer(Box::new(buffer)))?;
    dwrite(ctx, api, out, &addr.to_le_bytes())
}

/// DuplicateSoundBuffer — 実機: 二次バッファを別のオブジェクトとして複写する。
///
/// # 契約
/// - 拒む: 装置・バッファでない、読めない/書けない出力先なら `End`
/// - 後: NULL のバッファは出力に触れずに E_INVALIDARG @test(sake::guests comdsound::the_default_host_matches_windows)。一次バッファは DSERR_INVALIDCALL @test(sake::guests dsoundrandom::the_default_host_matches_windows)。バッファは音量・パン・周波数を写し、中身を共有し、位置が 0 の同じ版の別のバッファに複写して DS_OK。最後のエラーは ERROR_SXS_KEY_NOT_FOUND @test(sake::dsound dsound::the_dsound_scenario_matches_windows) @test(sake::guests dsdup8::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dsound>, (ComObject, ComObject, Va)) -> Result<Reply, End>)]
pub(crate) fn duplicate_sound_buffer(ctx: &mut Ctx<'_, '_, Dsound>, (this, buf, out): (ComObject, ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IDirectSound::DuplicateSoundBuffer";
    if let Err(answer) = ready_device(&mut ctx.dll_mut().objects, this.0).map_err(|halt| ended(API, halt))? {
        return Ok(Reply::Return(answer));
    }
    if out.get() == 0 || buf.0 == 0 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    let target = resolve_buffer(ctx, API, buf.0)?;
    let Kind::Buffer(buffer) = dobject(ctx, API, target)? else { return Err(unsupported(API, DsoundCase::DuplicateNonBuffer)) };
    if buffer.primary.is_some() {
        return Ok(Reply::Return(DSERR_INVALIDCALL));
    }
    // PCM のみ共有し、複製に元の通知先・再生位置・出力を継承させない。
    let copied = Buffer {
        volume: buffer.volume,
        pan: buffer.pan,
        freq: buffer.freq,
        ..new_buffer(buffer.version, buffer.flags, buffer.bytes, buffer.wave.clone(), buffer.primary, buffer.memory)
    };
    new_sound(ctx, API, out.get(), copied)?;
    ctx.set_last_error(WinError::SXS_KEY_NOT_FOUND)?;
    Ok(Reply::Return(DS_OK))
}

/// ゲストの番地 `at` の形式を読む。
#[flux_rs::spec(fn(&mut Ctx<Dsound>, &str, u32) -> Result<Wave, End>)]
fn read(ctx: &mut Ctx<'_, '_, Dsound>, api: &'static str, at: u32) -> Result<Wave, End> {
    let process = ctx.process();
    read_wave(&mut Guest::new(ctx.env(), process), Va::new(at)).map_err(|halt| ended(api, halt))
}
