//! DirectSound: dsound.dll の `DirectSoundCreate` と、IDirectSound・IDirectSoundBuffer の方法。
//!
//! オブジェクトはゲストのメモリの COM の区画 ([`sake::win::ole32::com`]) で、その番地から状態を引く。
//! バッファの音のデータはゲストのメモリに置き、Lock はその番地を返す。再生の位置は時計に
//! 錨を下ろして進める。返す値は Windows 実機の出力 (guest/dsound.golden) で確かめる。

#[cfg(flux)]
extern crate flux_core;

pub mod cases;
pub mod api;
pub mod buffer;
mod device;
mod endpoint;
mod needs;
pub mod notify;
mod playback;
#[cfg(kani)]
mod proofs;
mod stage;
pub mod vtables;
mod version;
mod wave;

use sake_save::Save;
use sake_ordered::BTreeMap;

pub(crate) use sake_dsound_core::object::{Kind, Object, Version};
pub(crate) use sake_dsound_core::state::{Buffer, Device, Notification, Play};

use kome::{ObjectId, ThreadId};

use sake::win::companions::Deed;
use sake::win::leaf::{Aggregation, Class, Hooks, Maker, enter};
use sake::win::ole32::com::guid;

/// dsound.dll の状態。
#[derive(Debug, Default, Save)]
pub struct Dsound {
    /// COM の区画の番地からオブジェクトへ。
    pub(crate) objects: BTreeMap<u32, Object>,
    /// 通知のスレッドからバッファのオブジェクトへ。
    pub(crate) services: BTreeMap<ThreadId, (u32, ObjectId)>,
    /// 書き込み位置からの錠がこのプロセスで一度でも成功したか。成功するまで、失敗する書き込み位置からの錠は最後のエラーを
    /// ERROR_SXS_KEY_NOT_FOUND にする (guest/dsoundrandom.golden の early と late、dslock.golden の from_cursor)。
    pub(crate) cursor_locked: bool,
}

sake::win::leaf::leaf!(Dsound, Dsound, interfaces &vtables::INTERFACES, classes &CLASSES, hooks Hooks { serve: Some(notify::service), release_host: Some(playback::release_host), ..Hooks::NONE });

/// CLSID_DirectSound {47D4D946-62E8-11CF-93BC-444553540000}。
const CLSID_DIRECT_SOUND: [u8; 16] = guid(0x47D4D946_62E8_11CF_93BC_444553540000);
/// CLSID_DirectSound8 {3901CC3F-84B5-4FA4-BA35-AA8172B8A09B}。
const CLSID_DIRECT_SOUND8: [u8; 16] = guid(0x3901CC3F_84B5_4FA4_BA35_AA8172B8A09B);

/// CoCreateInstance で作れるクラス。
static CLASSES: [Class; 2] = [
    Class { ids: &[CLSID_DIRECT_SOUND], deed: Deed::SoundClass, aggregation: Aggregation::Refused, make: Maker(|loans, process, at, _, iid| api::activate(&mut enter(loans, process, at)?, Version::Seven, iid)) },
    Class { ids: &[CLSID_DIRECT_SOUND8], deed: Deed::SoundClass, aggregation: Aggregation::Refused, make: Maker(|loans, process, at, _, iid| api::activate(&mut enter(loans, process, at)?, Version::Eight, iid)) },
];

/// この DLL の関数の表。src/ の下の `static APIS` を全て並べる。
static TABLES: &[&[sake::win::api::Api]] = &[
    &api::APIS,
];

impl sake::win::ctx::SetsLastError for Dsound {}
