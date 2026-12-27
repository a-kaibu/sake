//! dsound の関数の表 (`DirectSoundCreate`・`DirectSoundEnumerateA`)、オブジェクトを引くことと
//! 参照の数、IDirectSound の方法。バッファの方法は [`super::buffer`]、仮想関数の表は [`super::vtables`]。

mod devices;
use self::devices::{direct_sound_create, direct_sound_create8, direct_sound_enumerate_a};
pub(super) use self::devices::{names_device, activate};
mod buffers;
pub(super) use self::buffers::{create_sound_buffer, describes_buffer, duplicate_sound_buffer};
mod unknown;
pub(super) use self::unknown::{query_interface, add_ref, release};
use sake_num::{Absent, OrAbsent as _};
use crate::cases::DsoundCase;
use sake::win::env::abi::{self, Guest};
use kome::Resource;

use super::{Kind, Object};
use sake::end::End;
use sake::win::ctx::Ctx;
use super::Dsound;
use sake::guest::Va;
use sake::win::api::{Api, api, unsupported};
use sake::win::ole32::com::{Interface, guid};
use sake::win::state;

/// 実装している dsound の関数。
pub static APIS: [Api; 3] = [
    api!(Dsound, "DirectSoundCreate", direct_sound_create, loads SoundDevice),
    api!(Dsound, "DirectSoundCreate8", direct_sound_create8, loads SoundDevice),
    api!(Dsound, "DirectSoundEnumerateA", direct_sound_enumerate_a, loads Unmeasured),
];

pub(super) const DS_OK: u32 = 0;
pub(super) const E_INVALIDARG: u32 = 0x8007_0057;
pub(super) const E_NOINTERFACE: u32 = 0x8000_4002;
pub(super) const DSERR_CONTROLUNAVAIL: u32 = 0x8878_001E;
/// DSERR_ALLOCATED。
pub(super) const DSERR_ALLOCATED: u32 = 0x8878_000A;
/// E_NOTIMPL。
const E_NOTIMPL: u32 = 0x8000_4001;
pub(super) const DSERR_INVALIDCALL: u32 = 0x8878_0032;
/// 二次バッファのバイト数の範囲 (DSBSIZE_MIN から DSBSIZE_MAX、Windows 実機 guest/dsoundrandom.golden の create)。
const BUFFER_BYTES: std::ops::RangeInclusive<u32> = 4..=0x0FFF_FFFF;
pub(super) const DSERR_ALREADYINITIALIZED: u32 = 0x8878_0082;
/// DSERR_NODRIVER (音を出す装置を指さない GUID、guest/dsguid.golden)。
pub(super) const DSERR_NODRIVER: u32 = 0x8878_0078;
/// 協調レベルが足りない (DSERR_PRIOLEVELNEEDED)。
pub(super) const DSERR_PRIOLEVELNEEDED: u32 = 0x8878_0046;
pub(super) const DSERR_UNINITIALIZED: u32 = 0x8878_00AA;
pub(super) const SPEAKER_CONFIG: u32 = 0x0014_0004;

/// IID_IDirectSound。
pub(super) const IID_IDIRECTSOUND: [u8; 16] = guid(0x279AFA83_4981_11CE_A521_0020AF0BE560);
/// IID_IDirectSound8。
pub(super) const IID_IDIRECTSOUND8: [u8; 16] = guid(0xC50A7E93_F395_4834_9EF6_7FA99DE50966);
/// IID_IDirectSoundBuffer8。
pub(super) const IID_IDIRECTSOUNDBUFFER8: [u8; 16] = guid(0x6825A449_7524_4D82_920F_50E36AB3AB1E);
/// IID_IDirectSoundBuffer。
pub(super) const IID_IDIRECTSOUNDBUFFER: [u8; 16] = guid(0x279AFA85_4981_11CE_A521_0020AF0BE560);
/// IID_IDirectSoundNotify。
pub(super) const IID_IDIRECTSOUNDNOTIFY: [u8; 16] = guid(0xB0210783_89CD_11D0_AF08_00A0C925CD16);

/// ゲストのメモリの `len` バイト。読めなければ扱わない使い方。
#[flux_rs::spec(fn(&mut Ctx<Dsound>, &str, u32, u32) -> Result<Vec<u8>, End>)]
pub(super) fn dread(ctx: &mut Ctx<'_, '_, Dsound>, api: &'static str, addr: u32, len: u32) -> Result<Vec<u8>, End> {
    match abi::read_vec(ctx.process(), ctx.env(), Va::new(addr), sake::guest::host_len(len)).or_fault()? {
        Ok(bytes) => Ok(bytes),
        Err(_) => Err(unsupported(api, DsoundCase::UnreadableArgs)),
    }
}

/// ゲストのメモリへ書く。書けなければ扱わない使い方。
#[flux_rs::spec(fn(&mut Ctx<Dsound>, &str, u32, &[u8]) -> Result<(), End>)]
pub(super) fn dwrite(ctx: &mut Ctx<'_, '_, Dsound>, api: &'static str, addr: u32, bytes: &[u8]) -> Result<(), End> {
    match abi::write_bytes(ctx.process(), ctx.env(), Va::new(addr), bytes).or_fault()? {
        Ok(()) => Ok(()),
        Err(_) => Err(unsupported(api, DsoundCase::UnwritableOut)),
    }
}

/// バイト列の `at` からの小さい端の 16 ビット。足りなければ 0 (固定長の入力を読むので届かないことはない)。
pub(super) fn u16_at(bytes: &[u8], at: usize) -> u16 {
    bytes.get(at..).and_then(|tail| tail.first_chunk::<2>()).map(|chunk| u16::from_le_bytes(*chunk)).absent(Absent::PastEnd, 0)
}

/// バイト列の `at` からの小さい端の 32 ビット。足りなければ 0 (固定長の入力を読むので届かないことはない)。
pub(super) fn u32_at(bytes: &[u8], at: usize) -> u32 {
    bytes.get(at..).and_then(|tail| tail.first_chunk::<4>()).map(|chunk| u32::from_le_bytes(*chunk)).absent(Absent::PastEnd, 0)
}

/// 新しい COM の区画を作る。
#[flux_rs::spec(fn(&mut Ctx<Dsound>, &Interface, Kind) -> Result<u32, End>)]
pub(super) fn dnew_object(ctx: &mut Ctx<'_, '_, Dsound>, interface: &'static Interface, dobject: Kind) -> Result<u32, End> {
    let addr = ctx.com_object(interface)?;
    ctx.dll_mut().objects.insert(addr, Object { refs: 1, kind: dobject });
    Ok(addr)
}

/// オブジェクトの状態。DirectSound のオブジェクトでなければ扱わない使い方。
pub(super) fn dobject<'a>(ctx: &'a Ctx<'_, '_, Dsound>, api: &'static str, this: u32) -> Result<&'a Kind, End> {
    ctx.dll().objects.get(&this).map(|object| &object.kind).ok_or(unsupported(api, DsoundCase::NotDirectSoundObject))
}

/// そのオブジェクトの状態を書き換えられる形で返す (自らは変えない)。
#[flux_rs::spec(fn(&mut Ctx<Dsound>, &str, u32) -> Result<&mut Kind, End>)]
pub(super) fn dobject_mut<'a>(ctx: &'a mut Ctx<'_, '_, Dsound>, api: &'static str, this: u32) -> Result<&'a mut Kind, End> {
    ctx.dll_mut().objects.get_mut(&this).map(|object| &mut object.kind).ok_or(unsupported(api, DsoundCase::NotDirectSoundObject))
}

/// バッファのオブジェクトの番地 — IUnknown の facade なら本体に辿る。
pub(super) fn resolve_buffer(ctx: &Ctx<'_, '_, Dsound>, api: &'static str, this: u32) -> Result<u32, End> {
    match dobject(ctx, api, this)? {
        Kind::BufferUnknown { buffer } => Ok(*buffer),
        Kind::Device(_) | Kind::DeviceUnknown { .. } | Kind::Buffer(_) | Kind::Notify { .. } | Kind::NotifyUnknown { .. } => Ok(this),
    }
}

/// 参照を一つ増やす。増やした後の数を返す。
#[flux_rs::spec(fn(&mut Ctx<Dsound>, &str, u32) -> Result<u32, End>)]
pub(super) fn dretain(ctx: &mut Ctx<'_, '_, Dsound>, api: &'static str, this: u32) -> Result<u32, End> {
    let object = ctx.dll_mut().objects.get_mut(&this).ok_or(unsupported(api, DsoundCase::NotDirectSoundObject))?;
    object.refs = object.refs.checked_add(1).ok_or(End::Limit(Resource::Objects))?;
    Ok(object.refs)
}

/// オブジェクトと区画を外す。バッファなら通知のスレッドを起こして終わらせる。
#[flux_rs::spec(fn(&mut Ctx<Dsound>, u32) -> Result<(), End>)]
fn remove_object(ctx: &mut Ctx<'_, '_, Dsound>, this: u32) -> Result<(), End> {
    if matches!(ctx.dll_mut().objects.get(&this).map(|obj| &obj.kind), Some(Kind::Buffer(_))) {
        super::playback::advance(ctx, this)?;
    }
    let object = ctx.dll_mut().objects.remove(&this).ok_or(state("外す DirectSound のオブジェクトが無い"))?;
    if let Kind::Buffer(mut buffer) = object.kind {
        super::playback::close(&mut buffer, ctx.env(), this);
        if let Some((_, wake)) = buffer.notify_service {
            ctx.raise_signal(wake)?;
        }
        // DuplicateSoundBuffer が共有する PCM は最後のバッファで返す。
        if let Some((base, _)) = buffer.memory
            && !ctx.dll_mut().objects.values().any(|other| matches!(&other.kind, Kind::Buffer(b) if b.memory == buffer.memory))
        {
            ctx.free_pages(Va::new(base))?;
        }
        if let Some(device) = buffer.primary
            && let Some(Object { kind: Kind::Device(device), .. }) = ctx.dll_mut().objects.get_mut(&device)
        {
            device.primary_kept = Some(buffer);
        }
    }
    ctx.free_com_object(this)?;
    Ok(())
}

/// 参照を一つ手放す。0 になればオブジェクトと区画を外す。手放した後の数を返す。
///
/// Notify が生きているバッファは、見せる参照が 0 でも Notify のために残る。
#[flux_rs::spec(fn(&mut Ctx<Dsound>, &str, u32) -> Result<u32, End>)]
pub(super) fn ddrop(ctx: &mut Ctx<'_, '_, Dsound>, api: &'static str, this: u32) -> Result<u32, End> {
    let object = ctx.dll_mut().objects.get_mut(&this).ok_or(unsupported(api, DsoundCase::NotDirectSoundObject))?;
    object.refs = object.refs.saturating_sub(1);
    let refs = object.refs;
    if refs != 0 {
        return Ok(refs);
    }
    if matches!(&object.kind, Kind::Buffer(buffer) if buffer.notify_hold) {
        return Ok(refs);
    }
    let mut destroy_owner = None;
    if let Kind::Notify { buffer } = &object.kind {
        let owner = *buffer;
        if let Some(owner_object) = ctx.dll_mut().objects.get_mut(&owner)
            && let Kind::Buffer(owner_buffer) = &mut owner_object.kind
        {
            if owner_buffer.notify_object == Some(this) {
                owner_buffer.notify_object = None;
            }
            owner_buffer.notify_hold = false;
            if owner_object.refs == 0 {
                destroy_owner = Some(owner);
            }
        }
    }
    let held = match dobject(ctx, api, this)? {
        Kind::DeviceUnknown { device, holds: true } => Some(*device),
        Kind::DeviceUnknown { .. } | Kind::Device(_) | Kind::Buffer(_) | Kind::BufferUnknown { .. } | Kind::Notify { .. } | Kind::NotifyUnknown { .. } => None,
    };
    remove_object(ctx, this)?;
    if let Some(owner) = destroy_owner {
        remove_object(ctx, owner)?;
    }
    if let Some(device) = held {
        release_device(ctx, api, device)?;
    }
    Ok(refs)
}

/// facade が持つ装置の参照を一つ手放し、最後なら装置を外す。
///
/// # 契約
/// - 拒む: DirectSound のオブジェクトでなければ `End`
/// - 後: 装置の参照を一つ減らし、0 になれば装置と区画が無い @test(sake::guests comdsound::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dsound>, &str, u32) -> Result<(), End>)]
fn release_device(ctx: &mut Ctx<'_, '_, Dsound>, api: &'static str, device: u32) -> Result<(), End> {
    let object = ctx.dll_mut().objects.get_mut(&device).ok_or(unsupported(api, DsoundCase::NotDirectSoundObject))?;
    object.refs = object.refs.saturating_sub(1);
    if object.refs == 0 {
        remove_object(ctx, device)?;
    }
    Ok(())
}

/// 一次バッファの作ったときの周波数 — 実機は 22050 Hz・2 チャンネル・8 ビット (guest/dsound8.golden の primary-format)。
const PRIMARY_RATE: u32 = 22050;
/// 一次バッファの作ったときのチャンネル数。
const PRIMARY_CHANNELS: u16 = 2;
/// 一次バッファの作ったときのビットの数。
const PRIMARY_BITS: u16 = 8;

/// 一次バッファの GetCaps の大きさ — 実機は形式に依らず 0x8000 (guest/dsound8.golden の primary-caps)。
const PRIMARY_BYTES: u32 = 0x8000;

/// DSBCAPS_CTRL3D。
const DSBCAPS_CTRL3D: u32 = 0x10;
