//! インターフェイスの仮想関数の表。
//!
//! 並びは DirectX 7 SDK の dsound.h の宣言の順。実装していない方法は、呼ばれたら実装していない
//! import として止まる。IUnknown の facade (実機は本体とは別のポインタを返す) は同じ表を指す —
//! 集約の内側の不明 (IUnknown) として、方法は本体に委譲する。

use super::api::{add_ref, compact, create_sound_buffer, duplicate_sound_buffer, get_caps as get_device_caps, get_speaker_config, initialize, query_interface, release, set_cooperative_level, set_speaker_config};
use super::notify::set_notification_positions;
use super::buffer::{get_caps, get_current_position, get_format, get_frequency, get_pan, get_status, get_volume, initialize as buffer_initialize, lock, play, restore, set_current_position, set_format, set_frequency, set_pan, set_volume, stop, unlock};
use crate::win::api::{Api, api};
use crate::win::com::{Interface, Slot};

/// IDirectSound。
pub static IDIRECTSOUND: Interface = Interface {
    module: "dsound",
    name: "IDirectSound",
    slots: &[
        Slot::Api(api!("dsound", "IDirectSound::QueryInterface", query_interface, 3)),
        Slot::Api(api!("dsound", "IDirectSound::AddRef", add_ref, 1)),
        Slot::Api(api!("dsound", "IDirectSound::Release", release, 1)),
        Slot::Api(api!("dsound", "IDirectSound::CreateSoundBuffer", create_sound_buffer, 4)),
        Slot::Api(api!("dsound", "IDirectSound::GetCaps", get_device_caps, 2)),
        Slot::Api(api!("dsound", "IDirectSound::DuplicateSoundBuffer", duplicate_sound_buffer, 3)),
        Slot::Api(api!("dsound", "IDirectSound::SetCooperativeLevel", set_cooperative_level, 3)),
        Slot::Api(api!("dsound", "IDirectSound::Compact", compact, 1)),
        Slot::Api(api!("dsound", "IDirectSound::GetSpeakerConfig", get_speaker_config, 2)),
        Slot::Api(api!("dsound", "IDirectSound::SetSpeakerConfig", set_speaker_config, 2)),
        Slot::Api(api!("dsound", "IDirectSound::Initialize", initialize, 2)),
    ],
};

/// IDirectSound の IUnknown — 実機は本体とは別のポインタを返す (dsound.golden の qi-unk-same=0)。
/// 表は本体と同じで、方法は集約の内側として本体に委譲する。
pub static IDIRECTSOUND_UNKNOWN: Interface = Interface {
    module: "dsound",
    name: "IDirectSoundUnknown",
    slots: &[
        Slot::Api(api!("dsound", "IDirectSound::QueryInterface", query_interface, 3)),
        Slot::Api(api!("dsound", "IDirectSound::AddRef", add_ref, 1)),
        Slot::Api(api!("dsound", "IDirectSound::Release", release, 1)),
        Slot::Api(api!("dsound", "IDirectSound::CreateSoundBuffer", create_sound_buffer, 4)),
        Slot::Api(api!("dsound", "IDirectSound::GetCaps", get_device_caps, 2)),
        Slot::Api(api!("dsound", "IDirectSound::DuplicateSoundBuffer", duplicate_sound_buffer, 3)),
        Slot::Api(api!("dsound", "IDirectSound::SetCooperativeLevel", set_cooperative_level, 3)),
        Slot::Api(api!("dsound", "IDirectSound::Compact", compact, 1)),
        Slot::Api(api!("dsound", "IDirectSound::GetSpeakerConfig", get_speaker_config, 2)),
        Slot::Api(api!("dsound", "IDirectSound::SetSpeakerConfig", set_speaker_config, 2)),
        Slot::Api(api!("dsound", "IDirectSound::Initialize", initialize, 2)),
    ],
};

/// IDirectSoundBuffer。
pub static IDIRECTSOUNDBUFFER: Interface = Interface {
    module: "dsound",
    name: "IDirectSoundBuffer",
    slots: &[
        Slot::Api(api!("dsound", "IDirectSoundBuffer::QueryInterface", query_interface, 3)),
        Slot::Api(api!("dsound", "IDirectSoundBuffer::AddRef", add_ref, 1)),
        Slot::Api(api!("dsound", "IDirectSoundBuffer::Release", release, 1)),
        Slot::Api(api!("dsound", "IDirectSoundBuffer::GetCaps", get_caps, 2)),
        Slot::Api(api!("dsound", "IDirectSoundBuffer::GetCurrentPosition", get_current_position, 3)),
        Slot::Api(api!("dsound", "IDirectSoundBuffer::GetFormat", get_format, 4)),
        Slot::Api(api!("dsound", "IDirectSoundBuffer::GetVolume", get_volume, 2)),
        Slot::Api(api!("dsound", "IDirectSoundBuffer::GetPan", get_pan, 2)),
        Slot::Api(api!("dsound", "IDirectSoundBuffer::GetFrequency", get_frequency, 2)),
        Slot::Api(api!("dsound", "IDirectSoundBuffer::GetStatus", get_status, 2)),
        Slot::Api(api!("dsound", "IDirectSoundBuffer::Initialize", buffer_initialize, 3)),
        Slot::Api(api!("dsound", "IDirectSoundBuffer::Lock", lock, 8)),
        Slot::Api(api!("dsound", "IDirectSoundBuffer::Play", play, 4)),
        Slot::Api(api!("dsound", "IDirectSoundBuffer::SetCurrentPosition", set_current_position, 2)),
        Slot::Api(api!("dsound", "IDirectSoundBuffer::SetFormat", set_format, 2)),
        Slot::Api(api!("dsound", "IDirectSoundBuffer::SetVolume", set_volume, 2)),
        Slot::Api(api!("dsound", "IDirectSoundBuffer::SetPan", set_pan, 2)),
        Slot::Api(api!("dsound", "IDirectSoundBuffer::SetFrequency", set_frequency, 2)),
        Slot::Api(api!("dsound", "IDirectSoundBuffer::Stop", stop, 1)),
        Slot::Api(api!("dsound", "IDirectSoundBuffer::Unlock", unlock, 5)),
        Slot::Api(api!("dsound", "IDirectSoundBuffer::Restore", restore, 1)),
    ],
};

/// IDirectSoundBuffer の IUnknown — 本体とは別のポインタ (dsound.golden の buf-unk-same=0)。
pub static IDIRECTSOUNDBUFFER_UNKNOWN: Interface = Interface {
    module: "dsound",
    name: "IDirectSoundBufferUnknown",
    slots: &[
        Slot::Api(api!("dsound", "IDirectSoundBuffer::QueryInterface", query_interface, 3)),
        Slot::Api(api!("dsound", "IDirectSoundBuffer::AddRef", add_ref, 1)),
        Slot::Api(api!("dsound", "IDirectSoundBuffer::Release", release, 1)),
        Slot::Api(api!("dsound", "IDirectSoundBuffer::GetCaps", get_caps, 2)),
        Slot::Api(api!("dsound", "IDirectSoundBuffer::GetCurrentPosition", get_current_position, 3)),
        Slot::Api(api!("dsound", "IDirectSoundBuffer::GetFormat", get_format, 4)),
        Slot::Api(api!("dsound", "IDirectSoundBuffer::GetVolume", get_volume, 2)),
        Slot::Api(api!("dsound", "IDirectSoundBuffer::GetPan", get_pan, 2)),
        Slot::Api(api!("dsound", "IDirectSoundBuffer::GetFrequency", get_frequency, 2)),
        Slot::Api(api!("dsound", "IDirectSoundBuffer::GetStatus", get_status, 2)),
        Slot::Api(api!("dsound", "IDirectSoundBuffer::Initialize", buffer_initialize, 3)),
        Slot::Api(api!("dsound", "IDirectSoundBuffer::Lock", lock, 8)),
        Slot::Api(api!("dsound", "IDirectSoundBuffer::Play", play, 4)),
        Slot::Api(api!("dsound", "IDirectSoundBuffer::SetCurrentPosition", set_current_position, 2)),
        Slot::Api(api!("dsound", "IDirectSoundBuffer::SetFormat", set_format, 2)),
        Slot::Api(api!("dsound", "IDirectSoundBuffer::SetVolume", set_volume, 2)),
        Slot::Api(api!("dsound", "IDirectSoundBuffer::SetPan", set_pan, 2)),
        Slot::Api(api!("dsound", "IDirectSoundBuffer::SetFrequency", set_frequency, 2)),
        Slot::Api(api!("dsound", "IDirectSoundBuffer::Stop", stop, 1)),
        Slot::Api(api!("dsound", "IDirectSoundBuffer::Unlock", unlock, 5)),
        Slot::Api(api!("dsound", "IDirectSoundBuffer::Restore", restore, 1)),
    ],
};

/// IDirectSoundNotify。
pub static IDIRECTSOUNDNOTIFY: Interface = Interface {
    module: "dsound",
    name: "IDirectSoundNotify",
    slots: &[
        Slot::Api(api!("dsound", "IDirectSoundNotify::QueryInterface", query_interface, 3)),
        Slot::Api(api!("dsound", "IDirectSoundNotify::AddRef", add_ref, 1)),
        Slot::Api(api!("dsound", "IDirectSoundNotify::Release", release, 1)),
        Slot::Api(api!("dsound", "IDirectSoundNotify::SetNotificationPositions", set_notification_positions, 3)),
    ],
};

/// IDirectSoundNotify の IUnknown。
pub static IDIRECTSOUNDNOTIFY_UNKNOWN: Interface = Interface {
    module: "dsound",
    name: "IDirectSoundNotifyUnknown",
    slots: &[
        Slot::Api(api!("dsound", "IDirectSoundNotify::QueryInterface", query_interface, 3)),
        Slot::Api(api!("dsound", "IDirectSoundNotify::AddRef", add_ref, 1)),
        Slot::Api(api!("dsound", "IDirectSoundNotify::Release", release, 1)),
        Slot::Api(api!("dsound", "IDirectSoundNotify::SetNotificationPositions", set_notification_positions, 3)),
    ],
};
