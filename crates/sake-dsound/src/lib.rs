//! DirectSound: dsound.dll の `DirectSoundCreate` と、IDirectSound・IDirectSoundBuffer の方法。
//!
//! オブジェクトはゲストのメモリの COM の区画 ([`sake::win::ole32::com`]) で、その番地から状態を引く。
//! バッファの音のデータはゲストのメモリに置き、Lock はその番地を返す。再生の位置は時計に
//! 錨を下ろして進める。返す値は Windows 実機の出力 (guest/dsound.golden) で確かめる。

mod state;
pub(crate) use self::state::{Device, Play, Notification, Buffer};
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

use kome::{ObjectId, ThreadId};

use self::stage::Stage;
use sake_dsound_core::lock;
use sake::win::companions::Deed;
use sake::win::leaf::{Aggregation, Class, Hooks, Maker, enter};
use sake::win::ole32::com::guid;

/// 一つのオブジェクト。
#[derive(Debug, Save)]
pub(crate) struct Object {
    /// 参照の数。
    #[save(1)]
    pub(crate) refs: u32,
    /// 種類と状態。
    #[save(2)]
    pub(crate) kind: Kind,
}

/// オブジェクトの種類。
#[derive(Debug, Save)]
pub(crate) enum Kind {
    /// IDirectSound。
    #[save(1)]
    Device(#[save(1)] Device),
    /// IDirectSound の IUnknown — 実機は本体とは別のポインタを返す (dsound.golden の qi-unk-same=0)。
    /// 参照の数は別に数える。
    #[save(2)]
    DeviceUnknown {
        /// IDirectSound のオブジェクト。
        #[save(1)]
        device: u32,
        /// 装置の参照を一つ持つか (CoCreateInstance が IID_IUnknown で作った装置は、この facade だけが支える)。
        #[save(2)]
        holds: bool,
    },
    /// IDirectSoundBuffer。
    #[save(3)]
    Buffer(#[save(1)] Box<Buffer>),
    /// IDirectSoundBuffer の IUnknown — 本体とは別のポインタ (dsound.golden の buf-unk-same=0)。
    #[save(4)]
    BufferUnknown {
        /// IDirectSoundBuffer のオブジェクト。
        #[save(1)]
        buffer: u32,
    },
    /// IDirectSoundNotify。
    #[save(5)]
    Notify {
        /// 通知する IDirectSoundBuffer のオブジェクト。
        #[save(1)]
        buffer: u32,
    },
    /// IDirectSoundNotify の IUnknown。
    #[save(6)]
    NotifyUnknown {
        /// IDirectSoundNotify のオブジェクト。
        #[save(1)]
        notify: u32,
    },
}

/// 装置を作った関数の版 (DirectSoundCreate は 7、DirectSoundCreate8 は 8)。8 の装置は IDirectSound8 の照会と
/// VerifyCertification と 0x24 バイトの DSBUFFERDESC を受け、その装置のバッファは IDirectSoundBuffer8 の照会を受ける
/// (Windows 実機 guest/dsound8.golden)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(crate) enum Version {
    /// DirectSoundCreate の装置。
    #[save(1)]
    Seven,
    /// DirectSoundCreate8 の装置。
    #[save(2)]
    Eight,
}

impl Kind {
    /// `memory` を使うバッファならそのオブジェクトの錠の範囲、他は空。
    fn held_on(&self, memory: Option<(u32, u32)>) -> &[lock::Held] {
        match self {
            Self::Buffer(buffer) if buffer.memory == memory => &buffer.held,
            Self::Device(_) | Self::DeviceUnknown { .. } | Self::Buffer(_) | Self::BufferUnknown { .. } | Self::Notify { .. } | Self::NotifyUnknown { .. } => &[],
        }
    }
}

/// dsound.dll の状態。
#[derive(Debug, Default, Save)]
pub struct Dsound {
    /// COM の区画の番地からオブジェクトへ。
    #[save(1)]
    pub(crate) objects: BTreeMap<u32, Object>,
    /// 通知のスレッドからバッファのオブジェクトへ。
    #[save(2)]
    pub(crate) services: BTreeMap<ThreadId, (u32, ObjectId)>,
    /// 書き込み位置からの錠がこのプロセスで一度でも成功したか。成功するまで、失敗する書き込み位置からの錠は最後のエラーを
    /// ERROR_SXS_KEY_NOT_FOUND にする (guest/dsoundrandom.golden の early と late、dslock.golden の from_cursor)。
    #[save(3, absent = false)]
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
