//! 音量メーター (CreateAudioVolumeMeter) の COM のオブジェクト。IXAPO と IXAPOParameters は別のポインタで、参照の数は共通。
//! 値の計算は [`sake_xaudio2_core::meter`]。

use sake::end::End;
use sake::guest::{Va, host_len, le_bytes};
use sake::win::Reply;
use sake::win::api::{Api, api, unsupported};
use sake::win::args::{ComObject, Param};
use sake::win::ctx::Ctx;
use sake::win::ole32::com::{IID_IUNKNOWN, Interface, Slot, guid, wanted_iid};
use sake::win::state;
use sake_save::Save;
use sake_xaudio2_core::meter::{Asked, Extended, Level, Locked, Meter, Other, Support, Unreadable, lockable, registration, supports};
use sake_xaudio2_core::xapo::Interleaved;

use super::S_OK;
use super::cases::Xaudio2Case;
use super::making::extension_at;
use super::state::Xaudio2;

/// E_NOINTERFACE。
const E_NOINTERFACE: u32 = 0x8000_4002;
/// E_INVALIDARG。
const E_INVALIDARG: u32 = 0x8007_0057;
/// E_OUTOFMEMORY。
const E_OUTOFMEMORY: u32 = 0x8007_000E;
/// XAPO_E_FORMAT_UNSUPPORTED。
const UNSUPPORTED_FORMAT: u32 = 0x8897_0001;
/// 覚えている一つの音量メーター。
#[derive(Debug, Save)]
pub(super) struct Held {
    /// 状態。
    #[save(1)]
    pub(super) meter: Meter,
    /// IXAPOParameters の番地。
    #[save(2)]
    pub(super) parameters: u32,
}

/// CreateAudioVolumeMeter の表。
pub(crate) static APIS: [Api; 1] = [api!(Xaudio2_9, "CreateAudioVolumeMeter", create)];

/// 音量メーターの IXAPO。
pub(crate) static METER: Interface = Interface {
    module: sake::win::api::Dll::Xaudio2_9,
    name: "IXAPOVolumeMeter",
    slots: &[
        Slot::Api(api!(Xaudio2_9, "VolumeMeter::QueryInterface", query_interface)),
        Slot::Api(api!(Xaudio2_9, "VolumeMeter::AddRef", add_ref)),
        Slot::Api(api!(Xaudio2_9, "VolumeMeter::Release", release)),
        Slot::Api(api!(Xaudio2_9, "VolumeMeter::GetRegistrationProperties", get_registration_properties)),
        Slot::Api(api!(Xaudio2_9, "VolumeMeter::IsInputFormatSupported", is_input_format_supported)),
        Slot::Api(api!(Xaudio2_9, "VolumeMeter::IsOutputFormatSupported", is_output_format_supported)),
        Slot::Api(api!(Xaudio2_9, "VolumeMeter::Initialize", ignore_settings)),
        Slot::Api(api!(Xaudio2_9, "VolumeMeter::Reset", reset)),
        Slot::Api(api!(Xaudio2_9, "VolumeMeter::LockForProcess", lock_for_process)),
        Slot::Api(api!(Xaudio2_9, "VolumeMeter::UnlockForProcess", unlock_for_process)),
        Slot::Api(api!(Xaudio2_9, "VolumeMeter::Process", process)),
        Slot::Api(api!(Xaudio2_9, "VolumeMeter::CalcInputFrames", calc_frames)),
        Slot::Api(api!(Xaudio2_9, "VolumeMeter::CalcOutputFrames", calc_frames)),
    ],
};

/// 音量メーターの IXAPOParameters。
pub(crate) static PARAMETERS: Interface = Interface {
    module: sake::win::api::Dll::Xaudio2_9,
    name: "IXAPOParametersVolumeMeter",
    slots: &[
        Slot::Api(api!(Xaudio2_9, "VolumeMeter::QueryInterface", query_interface)),
        Slot::Api(api!(Xaudio2_9, "VolumeMeter::AddRef", add_ref)),
        Slot::Api(api!(Xaudio2_9, "VolumeMeter::Release", release)),
        Slot::Api(api!(Xaudio2_9, "VolumeMeter::SetParameters", ignore_settings)),
        Slot::Api(api!(Xaudio2_9, "VolumeMeter::GetParameters", get_parameters)),
    ],
};

/// CreateAudioVolumeMeter。
#[flux_rs::spec(fn(&mut Ctx<Xaudio2>, (Va,)) -> Result<Reply, End>)]
pub(crate) fn create(ctx: &mut Ctx<'_, '_, Xaudio2>, (out,): (Va,)) -> Result<Reply, End> {
    let object = ctx.com_object(&METER)?;
    let parameters = ctx.com_object(&PARAMETERS)?;
    if let Err(reply) = ctx.write_or_raise(out, &object.to_le_bytes())? {
        return Ok(reply);
    }
    let dll = ctx.dll_mut();
    dll.meters.insert(object, Held { meter: Meter::new(), parameters });
    dll.faces.insert(parameters, object);
    Ok(Reply::Return(S_OK))
}

/// どちらかの面 `this` の音量メーターの番地。
fn owner(ctx: &Ctx<'_, '_, Xaudio2>, this: u32) -> Result<u32, End> {
    let dll = ctx.dll();
    if dll.meters.contains_key(&this) {
        return Ok(this);
    }
    dll.faces.get(&this).copied().ok_or(state("XAudio2 の音量メーターでないポインタ"))
}

/// 面 `this` の音量メーター。
fn held<'a>(ctx: &'a mut Ctx<'_, '_, Xaudio2>, this: u32) -> Result<&'a mut Held, End> {
    let object = owner(ctx, this)?;
    ctx.dll_mut().meters.get_mut(&object).ok_or(state("XAudio2 の音量メーターが無い"))
}

/// QueryInterface。IUnknown と IXAPO は同じポインタ、IXAPOParameters は別のポインタ。
#[flux_rs::spec(fn(&mut Ctx<Xaudio2>, (ComObject, Va, Va)) -> Result<Reply, End>)]
pub(super) fn query_interface(ctx: &mut Ctx<'_, '_, Xaudio2>, (this, iid, out): (ComObject, Va, Va)) -> Result<Reply, End> {
    let object = owner(ctx, this.0)?;
    let wanted = match wanted_iid(ctx, iid, out)? {
        Ok(wanted) => wanted,
        Err(reply) => return Ok(reply),
    };
    let found = if wanted == IID_IUNKNOWN || wanted == guid(0xa410_b984, 0x9839, 0x4819, [0xa0, 0xbe, 0x28, 0x56, 0xae, 0x6b, 0x3a, 0xdb]) {
        object
    } else if wanted == guid(0x26d9_5c66, 0x80f2, 0x499a, [0xad, 0x54, 0x5a, 0xe7, 0xf0, 0x1c, 0x6d, 0x98]) {
        held(ctx, object)?.parameters
    } else {
        return Ok(Reply::Return(E_NOINTERFACE));
    };
    held(ctx, object)?.meter.add_ref();
    Ok(Reply::after(ctx.write_or_raise(out, &found.to_le_bytes())?, Reply::Return(S_OK)))
}

/// AddRef。
#[flux_rs::spec(fn(&mut Ctx<Xaudio2>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn add_ref(ctx: &mut Ctx<'_, '_, Xaudio2>, (this,): (ComObject,)) -> Result<Reply, End> {
    Ok(Reply::Return(held(ctx, this.0)?.meter.add_ref()))
}

/// Release。
#[flux_rs::spec(fn(&mut Ctx<Xaudio2>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn release(ctx: &mut Ctx<'_, '_, Xaudio2>, (this,): (ComObject,)) -> Result<Reply, End> {
    let object = owner(ctx, this.0)?;
    let left = held(ctx, object)?.meter.release();
    if left == 0 {
        let parameters = held(ctx, object)?.parameters;
        let dll = ctx.dll_mut();
        dll.meters.remove(&object);
        dll.faces.remove(&parameters);
        ctx.free_com_object(object)?;
        ctx.free_com_object(parameters)?;
    }
    Ok(Reply::Return(left))
}

/// GetRegistrationProperties。CoTaskMemAlloc と同じプロセスのヒープに取る。
#[flux_rs::spec(fn(&mut Ctx<Xaudio2>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn get_registration_properties(ctx: &mut Ctx<'_, '_, Xaudio2>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    owner(ctx, this.0)?;
    hand_out(ctx, &registration(), out, S_OK)
}

/// `bytes` をプロセスのヒープに取って書き、その番地を `out` に書いて `code` を返す。
#[flux_rs::spec(fn(&mut Ctx<Xaudio2>, &[u8], Va, u32) -> Result<Reply, End>)]
fn hand_out(ctx: &mut Ctx<'_, '_, Xaudio2>, bytes: &[u8], out: Va, code: u32) -> Result<Reply, End> {
    let size = u32::try_from(bytes.len()).map_err(|_| state("XAudio2 の形式の大きさ"))?;
    let Some(block) = ctx.heap_alloc(size)? else { return Ok(Reply::Return(E_OUTOFMEMORY)) };
    if let Err(reply) = ctx.write_or_raise(Va::new(block), bytes)? {
        return Ok(reply);
    }
    Ok(Reply::after(ctx.write_or_raise(out, &block.to_le_bytes())?, Reply::Return(code)))
}

/// 番地の WAVEFORMATEX (拡張形式なら後ろの欄も)。
#[flux_rs::spec(fn(&mut Ctx<Xaudio2>, Va) -> Result<Result<Asked, Reply>, End>)]
fn asked_at(ctx: &mut Ctx<'_, '_, Xaudio2>, at: Va) -> Result<Result<Asked, Reply>, End> {
    let [t0, t1, c0, c1, r0, r1, r2, r3, a0, a1, a2, a3, l0, l1, b0, b1] = match ctx.read_or_raise::<[u8; 16]>(at)? {
        Ok(bytes) => bytes,
        Err(reply) => return Ok(Err(reply)),
    };
    let mut asked = Asked {
        tag: u16::from_le_bytes([t0, t1]),
        channels: u16::from_le_bytes([c0, c1]),
        rate: u32::from_le_bytes([r0, r1, r2, r3]),
        average: u32::from_le_bytes([a0, a1, a2, a3]),
        align: u16::from_le_bytes([l0, l1]),
        bits: u16::from_le_bytes([b0, b1]),
        extended: None,
    };
    if asked.tag == sake_xaudio2_core::format::EXTENSIBLE {
        let ([x0, x1, _, _, m0, m1, m2, m3], subtype) = match extension_at(ctx, at)? {
            Ok(extension) => extension,
            Err(reply) => return Ok(Err(reply)),
        };
        asked.extended = Some(Extended { extra: u16::from_le_bytes([x0, x1]), mask: u32::from_le_bytes([m0, m1, m2, m3]), subtype });
    }
    Ok(Ok(asked))
}

/// IsInputFormatSupported。
#[flux_rs::spec(fn(&mut Ctx<Xaudio2>, (ComObject, Va, Va, Va)) -> Result<Reply, End>)]
pub(super) fn is_input_format_supported(ctx: &mut Ctx<'_, '_, Xaudio2>, (this, other, asked, near): (ComObject, Va, Va, Va)) -> Result<Reply, End> {
    format_supported(ctx, "VolumeMeter::IsInputFormatSupported", (this.0, other, asked, near))
}

/// IsOutputFormatSupported。
#[flux_rs::spec(fn(&mut Ctx<Xaudio2>, (ComObject, Va, Va, Va)) -> Result<Reply, End>)]
pub(super) fn is_output_format_supported(ctx: &mut Ctx<'_, '_, Xaudio2>, (this, other, asked, near): (ComObject, Va, Va, Va)) -> Result<Reply, End> {
    format_supported(ctx, "VolumeMeter::IsOutputFormatSupported", (this.0, other, asked, near))
}

/// 形式を受けるか。受けなければ、`near` に番地があれば近い形式をプロセスのヒープに書く。
#[flux_rs::spec(fn(&mut Ctx<Xaudio2>, &str, (u32, Va, Va, Va)) -> Result<Reply, End>)]
fn format_supported(ctx: &mut Ctx<'_, '_, Xaudio2>, api: &'static str, (this, other, asked, near): (u32, Va, Va, Va)) -> Result<Reply, End> {
    owner(ctx, this)?;
    let other = match asked_at(ctx, other)? {
        Ok(other) => Other { channels: other.channels, rate: other.rate },
        Err(reply) => return Ok(reply),
    };
    let asked = match asked_at(ctx, asked)? {
        Ok(asked) => asked,
        Err(reply) => return Ok(reply),
    };
    match supports(asked, other) {
        Support::Supported => Ok(Reply::Return(S_OK)),
        Support::Invalid => Ok(Reply::Return(E_INVALIDARG)),
        Support::Unmeasured => Err(unsupported(api, Xaudio2Case::MeterFormat)),
        Support::Nearest(bytes) => {
            if near.get() == 0 {
                return Ok(Reply::Return(UNSUPPORTED_FORMAT));
            }
            hand_out(ctx, &bytes, near, UNSUPPORTED_FORMAT)
        }
    }
}

/// Initialize と SetParameters。音量メーターに設定は無く、渡した値は使わない。
#[flux_rs::spec(fn(&mut Ctx<Xaudio2>, (ComObject, Va, Param)) -> Result<Reply, End>)]
pub(super) fn ignore_settings(ctx: &mut Ctx<'_, '_, Xaudio2>, (this, _data, _size): (ComObject, Va, Param)) -> Result<Reply, End> {
    owner(ctx, this.0)?;
    Ok(Reply::Return(S_OK))
}

/// Reset。
#[flux_rs::spec(fn(&mut Ctx<Xaudio2>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn reset(ctx: &mut Ctx<'_, '_, Xaudio2>, (this,): (ComObject,)) -> Result<Reply, End> {
    held(ctx, this.0)?.meter.reset();
    Ok(Reply::Return(S_OK))
}

/// 番地の XAPO_LOCKFORPROCESS_BUFFER_PARAMETERS の形式と最大の拍数。
#[flux_rs::spec(fn(&mut Ctx<Xaudio2>, Va) -> Result<Result<(Asked, u32), Reply>, End>)]
fn locking_at(ctx: &mut Ctx<'_, '_, Xaudio2>, at: Va) -> Result<Result<(Asked, u32), Reply>, End> {
    let [format, frames] = match ctx.read_or_raise::<[u32; 2]>(at)? {
        Ok(words) => words,
        Err(reply) => return Ok(Err(reply)),
    };
    Ok(match asked_at(ctx, Va::new(format))? {
        Ok(asked) => Ok((asked, frames)),
        Err(reply) => Err(reply),
    })
}

/// LockForProcess。入力と出力の先頭だけを見る。
#[flux_rs::spec(fn(&mut Ctx<Xaudio2>, (ComObject, Param, Va, Param, Va)) -> Result<Reply, End>)]
pub(super) fn lock_for_process(ctx: &mut Ctx<'_, '_, Xaudio2>, (this, _inputs, input, _outputs, output): (ComObject, Param, Va, Param, Va)) -> Result<Reply, End> {
    owner(ctx, this.0)?;
    let (asked, frames) = match locking_at(ctx, input)? {
        Ok(found) => found,
        Err(reply) => return Ok(reply),
    };
    let (made, _) = match locking_at(ctx, output)? {
        Ok(found) => found,
        Err(reply) => return Ok(reply),
    };
    if !lockable(asked, made) {
        return Ok(Reply::Return(UNSUPPORTED_FORMAT));
    }
    held(ctx, this.0)?.meter.lock(Locked { channels: asked.channels, frames });
    Ok(Reply::Return(S_OK))
}

/// UnlockForProcess。
#[flux_rs::spec(fn(&mut Ctx<Xaudio2>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn unlock_for_process(ctx: &mut Ctx<'_, '_, Xaudio2>, (this,): (ComObject,)) -> Result<Reply, End> {
    held(ctx, this.0)?.meter.unlock();
    Ok(Reply::Return(S_OK))
}

/// Process。標本は写さず、出力の旗と拍数に入力のものを書く。無音の旗か無効なら値は 0。
#[flux_rs::spec(fn(&mut Ctx<Xaudio2>, (ComObject, Param, Va, Param, Va, Param)) -> Result<Reply, End>)]
pub(super) fn process(ctx: &mut Ctx<'_, '_, Xaudio2>, (this, _inputs, input, _outputs, output, Param(enabled)): (ComObject, Param, Va, Param, Va, Param)) -> Result<Reply, End> {
    const API: &str = "VolumeMeter::Process";
    let Some(locked) = held(ctx, this.0)?.meter.locked() else { return Err(unsupported(API, Xaudio2Case::MeterUnlocked)) };
    let [data, flags, frames] = match ctx.read_or_raise::<[u32; 3]>(input)? {
        Ok(words) => words,
        Err(reply) => return Ok(reply),
    };
    if let Err(reply) = ctx.write_or_raise(output.wrapping_add(4), &le_bytes(&[flags, frames]))? {
        return Ok(reply);
    }
    let samples = if enabled == 0 || flags == 0 {
        None
    } else {
        let size = Interleaved { frames, channels: locked.channels }.bytes().ok_or(state("XAudio2 の一拍が大きすぎる"))?;
        match ctx.read_vec_or_raise(Va::new(data), host_len(size))? {
            Ok(samples) => Some(samples),
            Err(reply) => return Ok(reply),
        }
    };
    held(ctx, this.0)?.meter.process(samples.as_deref());
    Ok(Reply::Return(S_OK))
}

/// CalcInputFrames と CalcOutputFrames。拍の数は変わらない。
#[flux_rs::spec(fn(&mut Ctx<Xaudio2>, (ComObject, Param)) -> Result<Reply, End>)]
pub(super) fn calc_frames(ctx: &mut Ctx<'_, '_, Xaudio2>, (this, Param(frames)): (ComObject, Param)) -> Result<Reply, End> {
    owner(ctx, this.0)?;
    Ok(Reply::Return(frames))
}

/// GetParameters。XAUDIO2FX_VOLUMEMETER_LEVELS の欄の番地へチャンネルごとの値を書く。NULL の欄は飛ばす。大きさは見ない。
#[flux_rs::spec(fn(&mut Ctx<Xaudio2>, (ComObject, Va, Param)) -> Result<Reply, End>)]
pub(super) fn get_parameters(ctx: &mut Ctx<'_, '_, Xaudio2>, (this, data, _size): (ComObject, Va, Param)) -> Result<Reply, End> {
    const API: &str = "VolumeMeter::GetParameters";
    let [peaks, roots, channels] = match ctx.read_or_raise::<[u32; 3]>(data)? {
        Ok(words) => words,
        Err(reply) => return Ok(reply),
    };
    let levels: Vec<Level> = match held(ctx, this.0)?.meter.levels(channels) {
        Ok(levels) => levels.to_vec(),
        Err(Unreadable::Unlocked) => return Err(unsupported(API, Xaudio2Case::MeterUnlocked)),
        Err(Unreadable::TooMany) => return Err(unsupported(API, Xaudio2Case::MeterChannels)),
    };
    let tables: [(u32, Vec<u32>); 2] = [(peaks, levels.iter().map(|level| level.peak).collect()), (roots, levels.iter().map(|level| level.rms).collect())];
    for (to, words) in tables {
        if to != 0
            && let Err(reply) = ctx.write_or_raise(Va::new(to), &le_bytes(&words))?
        {
            return Ok(reply);
        }
    }
    Ok(Reply::Return(S_OK))
}
