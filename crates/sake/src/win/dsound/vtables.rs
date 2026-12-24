//! インターフェイスの仮想関数の表。
//!
//! 並びは DirectX 7 SDK の dsound.h の宣言の順。実装していない方法は、呼ばれたら実装していない
//! import として止まる。IUnknown の facade (実機は本体とは別のポインタを返す) は同じ表を指す —
//! 集約の内側の不明 (IUnknown) として、方法は本体に委譲する。

use super::api::{add_ref, create_sound_buffer, duplicate_sound_buffer, query_interface, release};
use super::device::{compact, get_caps as get_device_caps, get_speaker_config, set_cooperative_level, set_speaker_config, verify_certification};
use super::stage::initialize;
use super::notify::set_notification_positions;
use super::buffer::{get_caps, get_current_position, get_format, get_frequency, get_pan, get_status, get_volume, initialize as buffer_initialize, lock_buffer, play, restore, set_current_position, set_format, set_frequency, set_pan, set_volume, stop, unlock};
use crate::win::api::{Api, api};
use crate::win::ole32::com::{Interface, Slot};

/// IDirectSound。
pub static IDIRECTSOUND: Interface = Interface {
    module: crate::win::api::Dll::Dsound,
    name: "IDirectSound",
    slots: &[
        Slot::Api(api!(Dsound, "IDirectSound::QueryInterface", typed query_interface)),
        Slot::Api(api!(Dsound, "IDirectSound::AddRef", typed add_ref)),
        Slot::Api(api!(Dsound, "IDirectSound::Release", typed release)),
        Slot::Api(api!(Dsound, "IDirectSound::CreateSoundBuffer", typed create_sound_buffer)),
        Slot::Api(api!(Dsound, "IDirectSound::GetCaps", typed get_device_caps)),
        Slot::Api(api!(Dsound, "IDirectSound::DuplicateSoundBuffer", typed duplicate_sound_buffer)),
        Slot::Api(api!(Dsound, "IDirectSound::SetCooperativeLevel", typed set_cooperative_level)),
        Slot::Api(api!(Dsound, "IDirectSound::Compact", typed compact)),
        Slot::Api(api!(Dsound, "IDirectSound::GetSpeakerConfig", typed get_speaker_config)),
        Slot::Api(api!(Dsound, "IDirectSound::SetSpeakerConfig", typed set_speaker_config)),
        Slot::Api(api!(Dsound, "IDirectSound::Initialize", typed initialize)),
    ],
};

/// IDirectSound8 — IDirectSound の方法に VerifyCertification を足した表 (DirectSoundCreate8 の装置)。
pub static IDIRECTSOUND8: Interface = Interface {
    module: crate::win::api::Dll::Dsound,
    name: "IDirectSound8",
    slots: &[
        Slot::Api(api!(Dsound, "IDirectSound::QueryInterface", typed query_interface)),
        Slot::Api(api!(Dsound, "IDirectSound::AddRef", typed add_ref)),
        Slot::Api(api!(Dsound, "IDirectSound::Release", typed release)),
        Slot::Api(api!(Dsound, "IDirectSound::CreateSoundBuffer", typed create_sound_buffer)),
        Slot::Api(api!(Dsound, "IDirectSound::GetCaps", typed get_device_caps)),
        Slot::Api(api!(Dsound, "IDirectSound::DuplicateSoundBuffer", typed duplicate_sound_buffer)),
        Slot::Api(api!(Dsound, "IDirectSound::SetCooperativeLevel", typed set_cooperative_level)),
        Slot::Api(api!(Dsound, "IDirectSound::Compact", typed compact)),
        Slot::Api(api!(Dsound, "IDirectSound::GetSpeakerConfig", typed get_speaker_config)),
        Slot::Api(api!(Dsound, "IDirectSound::SetSpeakerConfig", typed set_speaker_config)),
        Slot::Api(api!(Dsound, "IDirectSound::Initialize", typed initialize)),
        Slot::Api(api!(Dsound, "IDirectSound8::VerifyCertification", typed verify_certification)),
    ],
};

/// IDirectSound の IUnknown — 実機は本体とは別のポインタを返す (dsound.golden の qi-unk-same=0)。
/// 表は本体と同じで、方法は集約の内側として本体に委譲する。
pub static IDIRECTSOUND_UNKNOWN: Interface = Interface {
    module: crate::win::api::Dll::Dsound,
    name: "IDirectSoundUnknown",
    slots: &[
        Slot::Api(api!(Dsound, "IDirectSound::QueryInterface", typed query_interface)),
        Slot::Api(api!(Dsound, "IDirectSound::AddRef", typed add_ref)),
        Slot::Api(api!(Dsound, "IDirectSound::Release", typed release)),
        Slot::Api(api!(Dsound, "IDirectSound::CreateSoundBuffer", typed create_sound_buffer)),
        Slot::Api(api!(Dsound, "IDirectSound::GetCaps", typed get_device_caps)),
        Slot::Api(api!(Dsound, "IDirectSound::DuplicateSoundBuffer", typed duplicate_sound_buffer)),
        Slot::Api(api!(Dsound, "IDirectSound::SetCooperativeLevel", typed set_cooperative_level)),
        Slot::Api(api!(Dsound, "IDirectSound::Compact", typed compact)),
        Slot::Api(api!(Dsound, "IDirectSound::GetSpeakerConfig", typed get_speaker_config)),
        Slot::Api(api!(Dsound, "IDirectSound::SetSpeakerConfig", typed set_speaker_config)),
        Slot::Api(api!(Dsound, "IDirectSound::Initialize", typed initialize)),
    ],
};

/// IDirectSoundBuffer。
pub static IDIRECTSOUNDBUFFER: Interface = Interface {
    module: crate::win::api::Dll::Dsound,
    name: "IDirectSoundBuffer",
    slots: &[
        Slot::Api(api!(Dsound, "IDirectSoundBuffer::QueryInterface", typed query_interface)),
        Slot::Api(api!(Dsound, "IDirectSoundBuffer::AddRef", typed add_ref)),
        Slot::Api(api!(Dsound, "IDirectSoundBuffer::Release", typed release)),
        Slot::Api(api!(Dsound, "IDirectSoundBuffer::GetCaps", typed get_caps)),
        Slot::Api(api!(Dsound, "IDirectSoundBuffer::GetCurrentPosition", typed get_current_position)),
        Slot::Api(api!(Dsound, "IDirectSoundBuffer::GetFormat", typed get_format)),
        Slot::Api(api!(Dsound, "IDirectSoundBuffer::GetVolume", typed get_volume)),
        Slot::Api(api!(Dsound, "IDirectSoundBuffer::GetPan", typed get_pan)),
        Slot::Api(api!(Dsound, "IDirectSoundBuffer::GetFrequency", typed get_frequency)),
        Slot::Api(api!(Dsound, "IDirectSoundBuffer::GetStatus", typed get_status)),
        Slot::Api(api!(Dsound, "IDirectSoundBuffer::Initialize", typed buffer_initialize)),
        Slot::Api(api!(Dsound, "IDirectSoundBuffer::Lock", typed lock_buffer)),
        Slot::Api(api!(Dsound, "IDirectSoundBuffer::Play", typed play)),
        Slot::Api(api!(Dsound, "IDirectSoundBuffer::SetCurrentPosition", typed set_current_position)),
        Slot::Api(api!(Dsound, "IDirectSoundBuffer::SetFormat", typed set_format)),
        Slot::Api(api!(Dsound, "IDirectSoundBuffer::SetVolume", typed set_volume)),
        Slot::Api(api!(Dsound, "IDirectSoundBuffer::SetPan", typed set_pan)),
        Slot::Api(api!(Dsound, "IDirectSoundBuffer::SetFrequency", typed set_frequency)),
        Slot::Api(api!(Dsound, "IDirectSoundBuffer::Stop", typed stop)),
        Slot::Api(api!(Dsound, "IDirectSoundBuffer::Unlock", typed unlock)),
        Slot::Api(api!(Dsound, "IDirectSoundBuffer::Restore", typed restore)),
    ],
};

/// IDirectSoundBuffer8 — IDirectSoundBuffer の方法に効果と資源の方法を足した表 (DirectSoundCreate8 の装置の二次バッファ)。
pub static IDIRECTSOUNDBUFFER8: Interface = Interface {
    module: crate::win::api::Dll::Dsound,
    name: "IDirectSoundBuffer8",
    slots: &[
        Slot::Api(api!(Dsound, "IDirectSoundBuffer::QueryInterface", typed query_interface)),
        Slot::Api(api!(Dsound, "IDirectSoundBuffer::AddRef", typed add_ref)),
        Slot::Api(api!(Dsound, "IDirectSoundBuffer::Release", typed release)),
        Slot::Api(api!(Dsound, "IDirectSoundBuffer::GetCaps", typed get_caps)),
        Slot::Api(api!(Dsound, "IDirectSoundBuffer::GetCurrentPosition", typed get_current_position)),
        Slot::Api(api!(Dsound, "IDirectSoundBuffer::GetFormat", typed get_format)),
        Slot::Api(api!(Dsound, "IDirectSoundBuffer::GetVolume", typed get_volume)),
        Slot::Api(api!(Dsound, "IDirectSoundBuffer::GetPan", typed get_pan)),
        Slot::Api(api!(Dsound, "IDirectSoundBuffer::GetFrequency", typed get_frequency)),
        Slot::Api(api!(Dsound, "IDirectSoundBuffer::GetStatus", typed get_status)),
        Slot::Api(api!(Dsound, "IDirectSoundBuffer::Initialize", typed buffer_initialize)),
        Slot::Api(api!(Dsound, "IDirectSoundBuffer::Lock", typed lock_buffer)),
        Slot::Api(api!(Dsound, "IDirectSoundBuffer::Play", typed play)),
        Slot::Api(api!(Dsound, "IDirectSoundBuffer::SetCurrentPosition", typed set_current_position)),
        Slot::Api(api!(Dsound, "IDirectSoundBuffer::SetFormat", typed set_format)),
        Slot::Api(api!(Dsound, "IDirectSoundBuffer::SetVolume", typed set_volume)),
        Slot::Api(api!(Dsound, "IDirectSoundBuffer::SetPan", typed set_pan)),
        Slot::Api(api!(Dsound, "IDirectSoundBuffer::SetFrequency", typed set_frequency)),
        Slot::Api(api!(Dsound, "IDirectSoundBuffer::Stop", typed stop)),
        Slot::Api(api!(Dsound, "IDirectSoundBuffer::Unlock", typed unlock)),
        Slot::Api(api!(Dsound, "IDirectSoundBuffer::Restore", typed restore)),
        Slot::Missing("IDirectSoundBuffer8::SetFX"),
        Slot::Missing("IDirectSoundBuffer8::AcquireResources"),
        Slot::Missing("IDirectSoundBuffer8::GetObjectInPath"),
    ],
};

/// IDirectSoundBuffer の IUnknown — 本体とは別のポインタ (dsound.golden の buf-unk-same=0)。
pub static IDIRECTSOUNDBUFFER_UNKNOWN: Interface = Interface {
    module: crate::win::api::Dll::Dsound,
    name: "IDirectSoundBufferUnknown",
    slots: &[
        Slot::Api(api!(Dsound, "IDirectSoundBuffer::QueryInterface", typed query_interface)),
        Slot::Api(api!(Dsound, "IDirectSoundBuffer::AddRef", typed add_ref)),
        Slot::Api(api!(Dsound, "IDirectSoundBuffer::Release", typed release)),
        Slot::Api(api!(Dsound, "IDirectSoundBuffer::GetCaps", typed get_caps)),
        Slot::Api(api!(Dsound, "IDirectSoundBuffer::GetCurrentPosition", typed get_current_position)),
        Slot::Api(api!(Dsound, "IDirectSoundBuffer::GetFormat", typed get_format)),
        Slot::Api(api!(Dsound, "IDirectSoundBuffer::GetVolume", typed get_volume)),
        Slot::Api(api!(Dsound, "IDirectSoundBuffer::GetPan", typed get_pan)),
        Slot::Api(api!(Dsound, "IDirectSoundBuffer::GetFrequency", typed get_frequency)),
        Slot::Api(api!(Dsound, "IDirectSoundBuffer::GetStatus", typed get_status)),
        Slot::Api(api!(Dsound, "IDirectSoundBuffer::Initialize", typed buffer_initialize)),
        Slot::Api(api!(Dsound, "IDirectSoundBuffer::Lock", typed lock_buffer)),
        Slot::Api(api!(Dsound, "IDirectSoundBuffer::Play", typed play)),
        Slot::Api(api!(Dsound, "IDirectSoundBuffer::SetCurrentPosition", typed set_current_position)),
        Slot::Api(api!(Dsound, "IDirectSoundBuffer::SetFormat", typed set_format)),
        Slot::Api(api!(Dsound, "IDirectSoundBuffer::SetVolume", typed set_volume)),
        Slot::Api(api!(Dsound, "IDirectSoundBuffer::SetPan", typed set_pan)),
        Slot::Api(api!(Dsound, "IDirectSoundBuffer::SetFrequency", typed set_frequency)),
        Slot::Api(api!(Dsound, "IDirectSoundBuffer::Stop", typed stop)),
        Slot::Api(api!(Dsound, "IDirectSoundBuffer::Unlock", typed unlock)),
        Slot::Api(api!(Dsound, "IDirectSoundBuffer::Restore", typed restore)),
    ],
};

/// IDirectSoundNotify。
pub static IDIRECTSOUNDNOTIFY: Interface = Interface {
    module: crate::win::api::Dll::Dsound,
    name: "IDirectSoundNotify",
    slots: &[
        Slot::Api(api!(Dsound, "IDirectSoundNotify::QueryInterface", typed query_interface)),
        Slot::Api(api!(Dsound, "IDirectSoundNotify::AddRef", typed add_ref)),
        Slot::Api(api!(Dsound, "IDirectSoundNotify::Release", typed release)),
        Slot::Api(api!(Dsound, "IDirectSoundNotify::SetNotificationPositions", typed set_notification_positions)),
    ],
};

/// IDirectSoundNotify の IUnknown。
pub static IDIRECTSOUNDNOTIFY_UNKNOWN: Interface = Interface {
    module: crate::win::api::Dll::Dsound,
    name: "IDirectSoundNotifyUnknown",
    slots: &[
        Slot::Api(api!(Dsound, "IDirectSoundNotify::QueryInterface", typed query_interface)),
        Slot::Api(api!(Dsound, "IDirectSoundNotify::AddRef", typed add_ref)),
        Slot::Api(api!(Dsound, "IDirectSoundNotify::Release", typed release)),
        Slot::Api(api!(Dsound, "IDirectSoundNotify::SetNotificationPositions", typed set_notification_positions)),
    ],
};
