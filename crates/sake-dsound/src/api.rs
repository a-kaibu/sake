//! dsound の関数の表 (`DirectSoundCreate`・`DirectSoundEnumerateA`)、オブジェクトを引くことと
//! 参照の数、IDirectSound の方法。バッファの方法は [`super::buffer`]、仮想関数の表は [`super::vtables`]。

mod devices;
pub(super) use sake_dsound_core::bytes::u32_at;
pub(super) use sake_dsound_core::result::{DSERR_INVALIDCALL, DSERR_NODRIVER, DS_OK, E_INVALIDARG};
use self::devices::{direct_sound_create, direct_sound_create8, direct_sound_enumerate_a};
pub(super) use self::devices::activate;
mod buffers;
pub(super) use self::buffers::{create_sound_buffer, duplicate_sound_buffer};
use crate::cases::DsoundCase;
use sake::win::env::abi::{self, Guest};

use super::{Kind, Object};
use sake::end::End;
use sake::win::ctx::Ctx;
use super::Dsound;
use sake::guest::Va;
use sake::win::api::{Api, api, unsupported};
use sake::win::ole32::com::Interface;

/// 実装している dsound の関数。
pub static APIS: [Api; 3] = [
    api!(Dsound, "DirectSoundCreate", direct_sound_create, loads SoundDevice),
    api!(Dsound, "DirectSoundCreate8", direct_sound_create8, loads SoundDevice),
    api!(Dsound, "DirectSoundEnumerateA", direct_sound_enumerate_a, loads Unmeasured),
];

/// E_NOTIMPL。
const E_NOTIMPL: u32 = 0x8000_4001;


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
