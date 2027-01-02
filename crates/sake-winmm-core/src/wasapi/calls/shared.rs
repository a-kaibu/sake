//! IAudioClient2 と IAudioClient3 の方法: オフロードと性質の問い、共有モードの周期と流れ (Windows 実機
//! guest/wasapiclient3.golden)。

use sake_winapi::args::{ComObject, Flags, ValueType};
use sake_winapi::guest::Va;
use sake_winapi::portable::WordOut;
use sake_winapi::step::{Halt, Operation, Step, refuse_fault};

use super::enumeration::done;
use super::formats::{UNSUPPORTED_FORMAT, client, read_format};
use super::pending::{Pending, operation, resumed};
use super::prepare::Request;
use super::streaming::{Then, caught};
use super::{AudioCase, Block, E_INVALIDARG, E_POINTER, Endpoints, S_OK, Wanting, give, put};
use crate::wasapi::audio::Chosen;
use crate::wasapi::format::{Verdict, mix};
use crate::wasapi::request::{self, LAST_CATEGORY, PERIOD_FRAMES, Properties};

/// AUDCLNT_E_ALREADY_INITIALIZED。
const ALREADY_INITIALIZED: u32 = 0x8889_0002;
/// AUDCLNT_E_INVALID_DEVICE_PERIOD。
const INVALID_PERIOD: u32 = 0x8889_0020;
/// オフロードでない終端の GetBufferSizeLimits の答え。
const NO_LIMITS: u32 = 0x8889_0024;

operation!(
    /// IAudioClient2::IsOffloadCapable。
    IsOffloadCapable, (ComObject, ValueType, Va), is_offload_capable
);
operation!(
    /// IAudioClient2::SetClientProperties。
    SetClientProperties, (ComObject, Va), set_client_properties
);
operation!(
    /// IAudioClient2::GetBufferSizeLimits。
    GetBufferSizeLimits, (ComObject, Va, ValueType, Va, Va), get_buffer_size_limits
);
operation!(
    /// IAudioClient3::GetSharedModeEnginePeriod。
    GetSharedModeEnginePeriod, (ComObject, Va, Va, Va, Va, Va), get_shared_mode_engine_period
);
operation!(
    /// IAudioClient3::GetCurrentSharedModeEnginePeriod。
    GetCurrentSharedModeEnginePeriod, (ComObject, WordOut, Va), get_current_shared_mode_engine_period
);
operation!(
    /// IAudioClient3::InitializeSharedAudioStream。
    InitializeSharedAudioStream, (ComObject, Flags, ValueType, Va, Va), initialize_shared_audio_stream
);

fn is_offload_capable(mut state: Endpoints<'_>, (this, category, out): (ComObject, ValueType, Va)) -> Result<Step<Wanting, Pending>, Halt> {
    client(&state, this.0)?;
    if out.get() == 0 || category.0 > LAST_CATEGORY {
        return Ok(done(E_INVALIDARG));
    }
    put(&mut state.guest, out, &0_u32.to_le_bytes())?;
    Ok(done(S_OK))
}

/// 番地 `at` の AudioClientProperties。大きさが 12 か 16 でなければ、他の欄は読まない。
fn read_properties(state: &mut Endpoints<'_>, at: Va) -> Result<Properties, Halt> {
    let [size] = refuse_fault(state.guest.words::<1>(at), AudioCase::UnreadableArgument)?;
    let (offload, category, options) = match size {
        12 => {
            let [_, offload, category] = refuse_fault(state.guest.words::<3>(at), AudioCase::UnreadableArgument)?;
            (offload, category, 0)
        }
        16 => {
            let [_, offload, category, options] = refuse_fault(state.guest.words::<4>(at), AudioCase::UnreadableArgument)?;
            (offload, category, options)
        }
        _ => (0, 0, 0),
    };
    Ok(Properties { size, offload, category, options })
}

fn set_client_properties(mut state: Endpoints<'_>, (this, at): (ComObject, Va)) -> Result<Step<Wanting, Pending>, Halt> {
    let client = client(&state, this.0)?;
    if at.get() == 0 {
        return Ok(done(E_POINTER));
    }
    if state.audio.streams.contains_key(&client) {
        return Ok(done(ALREADY_INITIALIZED));
    }
    let asked = read_properties(&mut state, at)?;
    let answer = request::properties(asked);
    if answer == S_OK {
        state.audio.chosen.insert(client, Chosen { category: asked.category, options: asked.options });
    }
    Ok(done(answer))
}

fn get_buffer_size_limits(state: Endpoints<'_>, (this, _, _, _, _): (ComObject, Va, ValueType, Va, Va)) -> Result<Step<Wanting, Pending>, Halt> {
    client(&state, this.0)?;
    Ok(done(NO_LIMITS))
}

fn get_shared_mode_engine_period(mut state: Endpoints<'_>, (this, format, usual, step, least, most): (ComObject, Va, Va, Va, Va, Va)) -> Result<Step<Wanting, Pending>, Halt> {
    client(&state, this.0)?;
    let outs = [usual, step, least, most];
    if format.get() == 0 || outs.iter().any(|out| out.get() == 0) {
        return Ok(done(E_INVALIDARG));
    }
    let accepted = matches!(read_format(&mut state.guest, format)?.verdict().map_err(|_| Halt::Refused(AudioCase::Format.into()))?, Verdict::Accepted(_));
    let frames = if accepted { PERIOD_FRAMES } else { 0 };
    for out in outs {
        put(&mut state.guest, out, &frames.to_le_bytes())?;
    }
    Ok(done(if accepted { S_OK } else { UNSUPPORTED_FORMAT }))
}

fn get_current_shared_mode_engine_period(state: Endpoints<'_>, (this, format, frames): (ComObject, WordOut, Va)) -> Result<Step<Wanting, Pending>, Halt> {
    client(&state, this.0)?;
    if format.at().get() == 0 || frames.get() == 0 {
        return Ok(done(E_POINTER));
    }
    Ok(Step::Ask(Wanting::Block { bytes: mix(), of: Block::Mix }, Pending::Current { format, frames: frames.get() }))
}

/// 混ぜる形式の写しの番地 `address` と周期のフレームの数を書く。
pub(super) fn current(mut state: Endpoints<'_>, (format, frames): (WordOut, u32), address: u32) -> Result<Step<Wanting, Pending>, Halt> {
    give(&mut state.guest, format, address)?;
    put(&mut state.guest, Va::new(frames), &PERIOD_FRAMES.to_le_bytes())?;
    Ok(done(S_OK))
}

fn initialize_shared_audio_stream(mut state: Endpoints<'_>, (this, flags, period, format, session): (ComObject, Flags, ValueType, Va, Va)) -> Result<Step<Wanting, Pending>, Halt> {
    let client = client(&state, this.0)?;
    if format.get() == 0 {
        return Ok(done(E_INVALIDARG));
    }
    if let Some(code) = request::shared_flags(flags.0) {
        return Ok(done(code));
    }
    let request = Request { mode: 0, flags: flags.0, length_low: 0, length_high: 0, format: format.get(), session: session.get() };
    // 用意した後と、据えた性質で用意できないときは、周期より先に答える。
    let chosen = state.audio.chosen.get(&client).copied();
    let settled = state.audio.streams.contains_key(&client) || chosen.is_some_and(|chosen| request::unplayable(chosen).is_some());
    if !settled {
        let code = match read_format(&mut state.guest, format)?.verdict().map_err(|_| Halt::Refused(AudioCase::Format.into()))? {
            Verdict::Accepted(_) if period.0 == 0 || period.0 == PERIOD_FRAMES => None,
            Verdict::Different if period.0 == 0 => Some(UNSUPPORTED_FORMAT),
            Verdict::Accepted(_) | Verdict::Different => Some(INVALID_PERIOD),
            Verdict::Broken => Some(E_INVALIDARG),
        };
        if let Some(code) = code {
            return Ok(done(code));
        }
    }
    caught(state, client, Then::Prepare { client, request })
}
