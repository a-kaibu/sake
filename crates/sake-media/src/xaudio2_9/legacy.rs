//! 2.7 にだけある IXAudio2 の方法と、引数や構造体が違う声の方法。

use super::args::{CreateFlags, DeviceIndex, EngineRef, Processor, StateFlags, VoiceRef};
use sake::end::End;
use sake::guest::{Va, le_bytes};
use sake::win::Reply;
use sake::win::api::unsupported;
use sake::win::ctx::Ctx;

use super::cases::Xaudio2Case;
use super::source::get_state;
use super::state::{Generation, Xaudio2, any_owner, voice};
use super::voice::put;
use super::{REFUSED, S_OK};

/// 出力の装置の数。
const DEVICES: u32 = 1;
/// 装置の番号の文字列 (winmm と dsound の既定の終端と同じ)。
const DEVICE_ID: &str = "{0.0.0.00000000}.{73616b65-0000-4000-8000-000000000001}";
/// 装置の表示の名前。
const DEVICE_NAME: &str = "Speakers (sake Audio Device)";
/// GlobalDefaultDevice (XAUDIO2_DEVICE_ROLE)。
const EVERY_ROLE: u32 = 0xF;
/// XAUDIO2_DEVICE_DETAILS の名前の欄の、WCHAR の数のバイト。
const NAME_BYTES: usize = 512;
/// 装置の形式 (WAVEFORMATEXTENSIBLE): 2 チャンネル 48000 Hz の 32 ビット整数 (guest/xaudio27.golden)。
const DEVICE_FORMAT: [u8; 40] = [
    0xFE, 0xFF, 2, 0, 0x80, 0xBB, 0, 0, 0x00, 0xDC, 0x05, 0, 8, 0, 32, 0, 22, 0, 32, 0, 3, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0x10, 0, 0x80, 0, 0, 0xAA, 0, 0x38, 0x9B, 0x71,
];

/// IXAudio2::GetDeviceCount。
#[flux_rs::spec(fn(&mut Ctx<Xaudio2>, (EngineRef, Va)) -> Result<Reply, End>)]
pub(super) fn get_device_count(ctx: &mut Ctx<'_, '_, Xaudio2>, (EngineRef(this), out): (EngineRef, Va)) -> Result<Reply, End> {
    any_owner(ctx, "IXAudio2::GetDeviceCount", this)?;
    put(ctx, out, &le_bytes(&[DEVICES]))
}

/// 名前の欄: UTF-16 の文字列と、残りは 0。
fn name_field(name: &str) -> Vec<u8> {
    let mut bytes: Vec<u8> = name.encode_utf16().flat_map(u16::to_le_bytes).collect();
    bytes.resize(NAME_BYTES, 0);
    bytes
}

/// IXAudio2::GetDeviceDetails — XAUDIO2_DEVICE_DETAILS。
#[flux_rs::spec(fn(&mut Ctx<Xaudio2>, (EngineRef, DeviceIndex, Va)) -> Result<Reply, End>)]
pub(super) fn get_device_details(ctx: &mut Ctx<'_, '_, Xaudio2>, (EngineRef(this), DeviceIndex(index), out): (EngineRef, DeviceIndex, Va)) -> Result<Reply, End> {
    any_owner(ctx, "IXAudio2::GetDeviceDetails", this)?;
    if index >= DEVICES {
        return Ok(Reply::Return(REFUSED));
    }
    let mut bytes = name_field(DEVICE_ID);
    bytes.extend(name_field(DEVICE_NAME));
    bytes.extend_from_slice(&EVERY_ROLE.to_le_bytes());
    bytes.extend_from_slice(&DEVICE_FORMAT);
    put(ctx, out, &bytes)
}

/// IXAudio2::Initialize — 旗とプロセッサの指定はどの値でも受ける (guest/xaudio27.golden)。
#[flux_rs::spec(fn(&mut Ctx<Xaudio2>, (EngineRef, CreateFlags, Processor)) -> Result<Reply, End>)]
pub(super) fn initialize(ctx: &mut Ctx<'_, '_, Xaudio2>, (EngineRef(this), CreateFlags(_flags), Processor(_processor)): (EngineRef, CreateFlags, Processor)) -> Result<Reply, End> {
    const API: &str = "IXAudio2::Initialize";
    let engine = any_owner(ctx, API, this)?;
    let held = ctx.dll_mut().instance_mut(engine)?;
    if held.generation != (Generation::Legacy { initialized: false }) {
        return Err(unsupported(API, Xaudio2Case::InitializedTwice));
    }
    held.generation = Generation::Legacy { initialized: true };
    Ok(Reply::Return(S_OK))
}

/// IXAudio2Voice::GetVoiceDetails (2.7) — 作った旗、チャンネルの数、周波数。今の旗の欄は無い。
#[flux_rs::spec(fn(&mut Ctx<Xaudio2>, (VoiceRef, Va)) -> Result<Reply, End>)]
pub(super) fn get_voice_details(ctx: &mut Ctx<'_, '_, Xaudio2>, (VoiceRef(this), out): (VoiceRef, Va)) -> Result<Reply, End> {
    let (_, found) = voice(ctx, "IXAudio2Voice::GetVoiceDetails", this)?;
    let words = [found.flags(), u32::from(found.channels().count()), found.rate().hertz()];
    if out.get() == 0 { Ok(Reply::Return(S_OK)) } else { put(ctx, out, &le_bytes(&words)) }
}

/// IXAudio2SourceVoice::GetState (2.7) — 旗の引数は無く、常に標本の数まで書く。
#[flux_rs::spec(fn(&mut Ctx<Xaudio2>, (VoiceRef, Va)) -> Result<Reply, End>)]
pub(super) fn get_source_state(ctx: &mut Ctx<'_, '_, Xaudio2>, (this, out): (VoiceRef, Va)) -> Result<Reply, End> {
    get_state(ctx, (this, out, StateFlags(0)))
}
