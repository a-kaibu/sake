//! COM のオブジェクトの種類と状態。

use sake_save::Save;

use crate::lock;
use crate::state::{Buffer, Device};

/// 一つのオブジェクト。
#[derive(Debug, Save)]
pub struct Object {
    /// 参照の数。
    pub refs: u32,
    /// 種類と状態。
    pub kind: Kind,
}

/// オブジェクトの種類。
#[derive(Debug, Save)]
pub enum Kind {
    /// IDirectSound。
    Device(Device),
    /// IDirectSound の IUnknown — 実機は本体とは別のポインタを返す (dsound.golden の qi-unk-same=0)。
    /// 参照の数は別に数える。
    DeviceUnknown {
        /// IDirectSound のオブジェクト。
        device: u32,
        /// 装置の参照を一つ持つか (CoCreateInstance が IID_IUnknown で作った装置は、この facade だけが支える)。
        holds: bool,
    },
    /// IDirectSoundBuffer。
    Buffer(Box<Buffer>),
    /// IDirectSoundBuffer の IUnknown — 本体とは別のポインタ (dsound.golden の buf-unk-same=0)。
    BufferUnknown {
        /// IDirectSoundBuffer のオブジェクト。
        buffer: u32,
    },
    /// IDirectSoundNotify。
    Notify {
        /// 通知する IDirectSoundBuffer のオブジェクト。
        buffer: u32,
    },
    /// IDirectSoundNotify の IUnknown。
    NotifyUnknown {
        /// IDirectSoundNotify のオブジェクト。
        notify: u32,
    },
}

/// 装置を作った関数の版 (DirectSoundCreate は 7、DirectSoundCreate8 は 8)。
///
/// 8 の装置は IDirectSound8 の照会と VerifyCertification と 0x24 バイトの DSBUFFERDESC を受け、その装置のバッファは IDirectSoundBuffer8 の照会を受ける
/// (Windows 実機 guest/dsound8.golden)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Version {
    /// DirectSoundCreate の装置。
    Seven,
    /// DirectSoundCreate8 の装置。
    Eight,
}

impl Kind {
    /// `memory` を使うバッファならそのオブジェクトの錠の範囲、他は空。
    #[must_use]
    pub fn held_on(&self, memory: Option<(u32, u32)>) -> &[lock::Held] {
        match self {
            Self::Buffer(buffer) if buffer.memory == memory => &buffer.held,
            Self::Device(_) | Self::DeviceUnknown { .. } | Self::Buffer(_) | Self::BufferUnknown { .. } | Self::Notify { .. } | Self::NotifyUnknown { .. } => &[],
        }
    }
}

/// 装置が Initialize を済ませたか (Windows 実機 guest/comdsound.golden)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Stage {
    /// CoCreateInstance で作ったまま: IUnknown の方法と Initialize だけが働き、他は DSERR_UNINITIALIZED。
    Fresh,
    /// DirectSoundCreate・DirectSoundCreate8 で作ったか、Initialize が成功した。
    Ready,
}
