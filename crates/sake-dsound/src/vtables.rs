//! インターフェイスの仮想関数の表。
//!
//! 並びは DirectX 7 SDK の dsound.h の宣言の順。実装していない方法は、呼ばれたら実装していない
//! import として止まる。IUnknown の facade (実機は本体とは別のポインタを返す) は同じ表を指す —
//! 集約の内側の不明 (IUnknown) として、方法は本体に委譲する。

use sake_dsound_core::creation::buffer as creation;
use sake_dsound_core::creation::duplicate;
use super::view::devices;
use sake_dsound_core::device;
use sake_dsound_core::com::{query, release as release_core};
use sake_dsound_core::notify as notify_core;
use super::buffer::buffers;
use sake_dsound_core::buffer::{controls, formats, locking, playing, queries};
use sake::win::api::api;
use sake::win::ole32::com::{Interface, Slot};

/// IDirectSound。
pub static IDIRECTSOUND: Interface = Interface {
    module: sake::win::api::Dll::Dsound,
    name: "IDirectSound",
    slots: &[
        Slot::Api(api!(Dsound, "IDirectSound::QueryInterface", narrow step(buffers) query::QueryInterface)),
        Slot::Api(api!(Dsound, "IDirectSound::AddRef", narrow pure(buffers) release_core::add_ref)),
        Slot::Api(api!(Dsound, "IDirectSound::Release", narrow step(buffers) release_core::Release)),
        Slot::Api(api!(Dsound, "IDirectSound::CreateSoundBuffer", narrow step(devices) creation::CreateSoundBuffer)),
        Slot::Api(api!(Dsound, "IDirectSound::GetCaps", narrow pure(devices) device::get_caps)),
        Slot::Api(api!(Dsound, "IDirectSound::DuplicateSoundBuffer", narrow step(devices) duplicate::DuplicateSoundBuffer)),
        Slot::Api(api!(Dsound, "IDirectSound::SetCooperativeLevel", narrow pure(devices) device::set_cooperative_level)),
        Slot::Api(api!(Dsound, "IDirectSound::Compact", narrow pure(devices) device::compact)),
        Slot::Api(api!(Dsound, "IDirectSound::GetSpeakerConfig", narrow pure(devices) device::get_speaker_config)),
        Slot::Api(api!(Dsound, "IDirectSound::SetSpeakerConfig", narrow pure(devices) device::set_speaker_config)),
        Slot::Api(api!(Dsound, "IDirectSound::Initialize", narrow pure(devices) device::initialize)),
    ],
};

/// IDirectSound8 — IDirectSound の方法に VerifyCertification を足した表 (DirectSoundCreate8 の装置)。
pub static IDIRECTSOUND8: Interface = Interface {
    module: sake::win::api::Dll::Dsound,
    name: "IDirectSound8",
    slots: &[
        Slot::Api(api!(Dsound, "IDirectSound::QueryInterface", narrow step(buffers) query::QueryInterface)),
        Slot::Api(api!(Dsound, "IDirectSound::AddRef", narrow pure(buffers) release_core::add_ref)),
        Slot::Api(api!(Dsound, "IDirectSound::Release", narrow step(buffers) release_core::Release)),
        Slot::Api(api!(Dsound, "IDirectSound::CreateSoundBuffer", narrow step(devices) creation::CreateSoundBuffer)),
        Slot::Api(api!(Dsound, "IDirectSound::GetCaps", narrow pure(devices) device::get_caps)),
        Slot::Api(api!(Dsound, "IDirectSound::DuplicateSoundBuffer", narrow step(devices) duplicate::DuplicateSoundBuffer)),
        Slot::Api(api!(Dsound, "IDirectSound::SetCooperativeLevel", narrow pure(devices) device::set_cooperative_level)),
        Slot::Api(api!(Dsound, "IDirectSound::Compact", narrow pure(devices) device::compact)),
        Slot::Api(api!(Dsound, "IDirectSound::GetSpeakerConfig", narrow pure(devices) device::get_speaker_config)),
        Slot::Api(api!(Dsound, "IDirectSound::SetSpeakerConfig", narrow pure(devices) device::set_speaker_config)),
        Slot::Api(api!(Dsound, "IDirectSound::Initialize", narrow pure(devices) device::initialize)),
        Slot::Api(api!(Dsound, "IDirectSound8::VerifyCertification", narrow pure(devices) device::verify_certification)),
    ],
};

/// IDirectSound の IUnknown — 実機は本体とは別のポインタを返す (dsound.golden の qi-unk-same=0)。
/// 表は本体と同じで、方法は集約の内側として本体に委譲する。
pub static IDIRECTSOUND_UNKNOWN: Interface = Interface {
    module: sake::win::api::Dll::Dsound,
    name: "IDirectSoundUnknown",
    slots: &[
        Slot::Api(api!(Dsound, "IDirectSound::QueryInterface", narrow step(buffers) query::QueryInterface)),
        Slot::Api(api!(Dsound, "IDirectSound::AddRef", narrow pure(buffers) release_core::add_ref)),
        Slot::Api(api!(Dsound, "IDirectSound::Release", narrow step(buffers) release_core::Release)),
        Slot::Api(api!(Dsound, "IDirectSound::CreateSoundBuffer", narrow step(devices) creation::CreateSoundBuffer)),
        Slot::Api(api!(Dsound, "IDirectSound::GetCaps", narrow pure(devices) device::get_caps)),
        Slot::Api(api!(Dsound, "IDirectSound::DuplicateSoundBuffer", narrow step(devices) duplicate::DuplicateSoundBuffer)),
        Slot::Api(api!(Dsound, "IDirectSound::SetCooperativeLevel", narrow pure(devices) device::set_cooperative_level)),
        Slot::Api(api!(Dsound, "IDirectSound::Compact", narrow pure(devices) device::compact)),
        Slot::Api(api!(Dsound, "IDirectSound::GetSpeakerConfig", narrow pure(devices) device::get_speaker_config)),
        Slot::Api(api!(Dsound, "IDirectSound::SetSpeakerConfig", narrow pure(devices) device::set_speaker_config)),
        Slot::Api(api!(Dsound, "IDirectSound::Initialize", narrow pure(devices) device::initialize)),
    ],
};

/// IDirectSoundBuffer。
pub static IDIRECTSOUNDBUFFER: Interface = Interface {
    module: sake::win::api::Dll::Dsound,
    name: "IDirectSoundBuffer",
    slots: &[
        Slot::Api(api!(Dsound, "IDirectSoundBuffer::QueryInterface", narrow step(buffers) query::QueryInterface)),
        Slot::Api(api!(Dsound, "IDirectSoundBuffer::AddRef", narrow pure(buffers) release_core::add_ref)),
        Slot::Api(api!(Dsound, "IDirectSoundBuffer::Release", narrow step(buffers) release_core::Release)),
        Slot::Api(api!(Dsound, "IDirectSoundBuffer::GetCaps", narrow pure(buffers) queries::get_caps)),
        Slot::Api(api!(Dsound, "IDirectSoundBuffer::GetCurrentPosition", narrow pure(buffers) queries::get_current_position)),
        Slot::Api(api!(Dsound, "IDirectSoundBuffer::GetFormat", narrow pure(buffers) queries::get_format)),
        Slot::Api(api!(Dsound, "IDirectSoundBuffer::GetVolume", narrow pure(buffers) controls::get_volume)),
        Slot::Api(api!(Dsound, "IDirectSoundBuffer::GetPan", narrow pure(buffers) controls::get_pan)),
        Slot::Api(api!(Dsound, "IDirectSoundBuffer::GetFrequency", narrow pure(buffers) controls::get_frequency)),
        Slot::Api(api!(Dsound, "IDirectSoundBuffer::GetStatus", narrow pure(buffers) queries::get_status)),
        Slot::Api(api!(Dsound, "IDirectSoundBuffer::Initialize", narrow pure(buffers) formats::initialize)),
        Slot::Api(api!(Dsound, "IDirectSoundBuffer::Lock", narrow step(buffers) locking::Lock)),
        Slot::Api(api!(Dsound, "IDirectSoundBuffer::Play", narrow step(buffers) playing::Play)),
        Slot::Api(api!(Dsound, "IDirectSoundBuffer::SetCurrentPosition", narrow step(buffers) playing::SetCurrentPosition)),
        Slot::Api(api!(Dsound, "IDirectSoundBuffer::SetFormat", narrow pure(buffers) formats::set_format)),
        Slot::Api(api!(Dsound, "IDirectSoundBuffer::SetVolume", narrow step(buffers) controls::SetVolume)),
        Slot::Api(api!(Dsound, "IDirectSoundBuffer::SetPan", narrow step(buffers) controls::SetPan)),
        Slot::Api(api!(Dsound, "IDirectSoundBuffer::SetFrequency", narrow step(buffers) playing::SetFrequency)),
        Slot::Api(api!(Dsound, "IDirectSoundBuffer::Stop", narrow step(buffers) playing::Stop)),
        Slot::Api(api!(Dsound, "IDirectSoundBuffer::Unlock", narrow pure(buffers) locking::unlock)),
        Slot::Api(api!(Dsound, "IDirectSoundBuffer::Restore", narrow pure(buffers) formats::restore)),
    ],
};

/// IDirectSoundBuffer8 — IDirectSoundBuffer の方法に効果と資源の方法を足した表 (DirectSoundCreate8 の装置の二次バッファ)。
pub static IDIRECTSOUNDBUFFER8: Interface = Interface {
    module: sake::win::api::Dll::Dsound,
    name: "IDirectSoundBuffer8",
    slots: &[
        Slot::Api(api!(Dsound, "IDirectSoundBuffer::QueryInterface", narrow step(buffers) query::QueryInterface)),
        Slot::Api(api!(Dsound, "IDirectSoundBuffer::AddRef", narrow pure(buffers) release_core::add_ref)),
        Slot::Api(api!(Dsound, "IDirectSoundBuffer::Release", narrow step(buffers) release_core::Release)),
        Slot::Api(api!(Dsound, "IDirectSoundBuffer::GetCaps", narrow pure(buffers) queries::get_caps)),
        Slot::Api(api!(Dsound, "IDirectSoundBuffer::GetCurrentPosition", narrow pure(buffers) queries::get_current_position)),
        Slot::Api(api!(Dsound, "IDirectSoundBuffer::GetFormat", narrow pure(buffers) queries::get_format)),
        Slot::Api(api!(Dsound, "IDirectSoundBuffer::GetVolume", narrow pure(buffers) controls::get_volume)),
        Slot::Api(api!(Dsound, "IDirectSoundBuffer::GetPan", narrow pure(buffers) controls::get_pan)),
        Slot::Api(api!(Dsound, "IDirectSoundBuffer::GetFrequency", narrow pure(buffers) controls::get_frequency)),
        Slot::Api(api!(Dsound, "IDirectSoundBuffer::GetStatus", narrow pure(buffers) queries::get_status)),
        Slot::Api(api!(Dsound, "IDirectSoundBuffer::Initialize", narrow pure(buffers) formats::initialize)),
        Slot::Api(api!(Dsound, "IDirectSoundBuffer::Lock", narrow step(buffers) locking::Lock)),
        Slot::Api(api!(Dsound, "IDirectSoundBuffer::Play", narrow step(buffers) playing::Play)),
        Slot::Api(api!(Dsound, "IDirectSoundBuffer::SetCurrentPosition", narrow step(buffers) playing::SetCurrentPosition)),
        Slot::Api(api!(Dsound, "IDirectSoundBuffer::SetFormat", narrow pure(buffers) formats::set_format)),
        Slot::Api(api!(Dsound, "IDirectSoundBuffer::SetVolume", narrow step(buffers) controls::SetVolume)),
        Slot::Api(api!(Dsound, "IDirectSoundBuffer::SetPan", narrow step(buffers) controls::SetPan)),
        Slot::Api(api!(Dsound, "IDirectSoundBuffer::SetFrequency", narrow step(buffers) playing::SetFrequency)),
        Slot::Api(api!(Dsound, "IDirectSoundBuffer::Stop", narrow step(buffers) playing::Stop)),
        Slot::Api(api!(Dsound, "IDirectSoundBuffer::Unlock", narrow pure(buffers) locking::unlock)),
        Slot::Api(api!(Dsound, "IDirectSoundBuffer::Restore", narrow pure(buffers) formats::restore)),
        Slot::Missing("IDirectSoundBuffer8::SetFX"),
        Slot::Missing("IDirectSoundBuffer8::AcquireResources"),
        Slot::Missing("IDirectSoundBuffer8::GetObjectInPath"),
    ],
};

/// IDirectSoundBuffer の IUnknown — 本体とは別のポインタ (dsound.golden の buf-unk-same=0)。
pub static IDIRECTSOUNDBUFFER_UNKNOWN: Interface = Interface {
    module: sake::win::api::Dll::Dsound,
    name: "IDirectSoundBufferUnknown",
    slots: &[
        Slot::Api(api!(Dsound, "IDirectSoundBuffer::QueryInterface", narrow step(buffers) query::QueryInterface)),
        Slot::Api(api!(Dsound, "IDirectSoundBuffer::AddRef", narrow pure(buffers) release_core::add_ref)),
        Slot::Api(api!(Dsound, "IDirectSoundBuffer::Release", narrow step(buffers) release_core::Release)),
        Slot::Api(api!(Dsound, "IDirectSoundBuffer::GetCaps", narrow pure(buffers) queries::get_caps)),
        Slot::Api(api!(Dsound, "IDirectSoundBuffer::GetCurrentPosition", narrow pure(buffers) queries::get_current_position)),
        Slot::Api(api!(Dsound, "IDirectSoundBuffer::GetFormat", narrow pure(buffers) queries::get_format)),
        Slot::Api(api!(Dsound, "IDirectSoundBuffer::GetVolume", narrow pure(buffers) controls::get_volume)),
        Slot::Api(api!(Dsound, "IDirectSoundBuffer::GetPan", narrow pure(buffers) controls::get_pan)),
        Slot::Api(api!(Dsound, "IDirectSoundBuffer::GetFrequency", narrow pure(buffers) controls::get_frequency)),
        Slot::Api(api!(Dsound, "IDirectSoundBuffer::GetStatus", narrow pure(buffers) queries::get_status)),
        Slot::Api(api!(Dsound, "IDirectSoundBuffer::Initialize", narrow pure(buffers) formats::initialize)),
        Slot::Api(api!(Dsound, "IDirectSoundBuffer::Lock", narrow step(buffers) locking::Lock)),
        Slot::Api(api!(Dsound, "IDirectSoundBuffer::Play", narrow step(buffers) playing::Play)),
        Slot::Api(api!(Dsound, "IDirectSoundBuffer::SetCurrentPosition", narrow step(buffers) playing::SetCurrentPosition)),
        Slot::Api(api!(Dsound, "IDirectSoundBuffer::SetFormat", narrow pure(buffers) formats::set_format)),
        Slot::Api(api!(Dsound, "IDirectSoundBuffer::SetVolume", narrow step(buffers) controls::SetVolume)),
        Slot::Api(api!(Dsound, "IDirectSoundBuffer::SetPan", narrow step(buffers) controls::SetPan)),
        Slot::Api(api!(Dsound, "IDirectSoundBuffer::SetFrequency", narrow step(buffers) playing::SetFrequency)),
        Slot::Api(api!(Dsound, "IDirectSoundBuffer::Stop", narrow step(buffers) playing::Stop)),
        Slot::Api(api!(Dsound, "IDirectSoundBuffer::Unlock", narrow pure(buffers) locking::unlock)),
        Slot::Api(api!(Dsound, "IDirectSoundBuffer::Restore", narrow pure(buffers) formats::restore)),
    ],
};

/// IDirectSoundNotify。
pub static IDIRECTSOUNDNOTIFY: Interface = Interface {
    module: sake::win::api::Dll::Dsound,
    name: "IDirectSoundNotify",
    slots: &[
        Slot::Api(api!(Dsound, "IDirectSoundNotify::QueryInterface", narrow step(buffers) query::QueryInterface)),
        Slot::Api(api!(Dsound, "IDirectSoundNotify::AddRef", narrow pure(buffers) release_core::add_ref)),
        Slot::Api(api!(Dsound, "IDirectSoundNotify::Release", narrow step(buffers) release_core::Release)),
        Slot::Api(api!(Dsound, "IDirectSoundNotify::SetNotificationPositions", narrow step(buffers) notify_core::SetNotificationPositions)),
    ],
};

/// IDirectSoundNotify の IUnknown。
pub static IDIRECTSOUNDNOTIFY_UNKNOWN: Interface = Interface {
    module: sake::win::api::Dll::Dsound,
    name: "IDirectSoundNotifyUnknown",
    slots: &[
        Slot::Api(api!(Dsound, "IDirectSoundNotify::QueryInterface", narrow step(buffers) query::QueryInterface)),
        Slot::Api(api!(Dsound, "IDirectSoundNotify::AddRef", narrow pure(buffers) release_core::add_ref)),
        Slot::Api(api!(Dsound, "IDirectSoundNotify::Release", narrow step(buffers) release_core::Release)),
        Slot::Api(api!(Dsound, "IDirectSoundNotify::SetNotificationPositions", narrow step(buffers) notify_core::SetNotificationPositions)),
    ],
};

/// この DLL のインターフェイスの全て。保存は名前で書くので、ここから引けないものはゲストに渡せない。
pub static INTERFACES: [&Interface; 8] = [
    &IDIRECTSOUND,
    &IDIRECTSOUND8,
    &IDIRECTSOUND_UNKNOWN,
    &IDIRECTSOUNDBUFFER,
    &IDIRECTSOUNDBUFFER8,
    &IDIRECTSOUNDBUFFER_UNKNOWN,
    &IDIRECTSOUNDNOTIFY,
    &IDIRECTSOUNDNOTIFY_UNKNOWN,
];
