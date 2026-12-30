//! dsound の関数の表 (`DirectSoundCreate`・`DirectSoundEnumerateA`)、CoCreateInstance と、通知と出力が引くオブジェクト。仮想関数の表は [`super::vtables`]。

mod devices;
use self::devices::direct_sound_enumerate_a;
pub(super) use self::devices::activate;
pub(super) use sake_dsound_core::result::{DS_OK, E_INVALIDARG};

use super::Kind;
use super::Dsound;
use super::view::devices as view;
use crate::cases::DsoundCase;
use sake::end::End;
use sake::guest::Va;
use sake::win::ctx::Ctx;
use sake::win::env::abi::{self, Guest};
use sake::win::api::{Api, api, unsupported};
use sake_dsound_core::creation::device as creation;

/// 実装している dsound の関数。
pub static APIS: [Api; 3] = [
    api!(Dsound, "DirectSoundCreate", narrow step(view) creation::DirectSoundCreate<false>, loads SoundDevice),
    api!(Dsound, "DirectSoundCreate8", narrow step(view) creation::DirectSoundCreate<true>, loads SoundDevice),
    api!(Dsound, "DirectSoundEnumerateA", direct_sound_enumerate_a, loads Unmeasured),
];

/// ゲストのメモリの `len` バイト。読めなければ扱わない使い方。
#[flux_rs::spec(fn(&mut Ctx<Dsound>, &str, u32, u32) -> Result<Vec<u8>, End>)]
pub(super) fn dread(ctx: &mut Ctx<'_, '_, Dsound>, api: &'static str, addr: u32, len: u32) -> Result<Vec<u8>, End> {
    match abi::read_vec(ctx.process(), ctx.env(), Va::new(addr), sake::guest::host_len(len)).or_fault()? {
        Ok(bytes) => Ok(bytes),
        Err(_) => Err(unsupported(api, DsoundCase::UnreadableArgs)),
    }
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
