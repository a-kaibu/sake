//! IAudioClient の用意 (Initialize)。装置を今まで進めてから、形式を確かめて区画を確保し、流れを開く。

use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;
use sake_winapi::args::{ComObject, Flags, ValueType};
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::portable::LargeInteger;
use sake_winapi::step::{Answer, Halt, Operation, Step, refuse_fault};

use super::enumeration::done;
use super::formats::{EXCLUSIVE, UNSUPPORTED_FORMAT, client, read_format};
use super::pending::{Pending, operation, resumed};
use super::streaming::{Then, caught};
use super::{AudioCase, E_INVALIDARG, E_POINTER, Endpoints, S_OK, Wanting};
use crate::wasapi::Halves;
use crate::wasapi::convert;
use crate::wasapi::format::{Converted, Layout, RATE, Verdict};
use crate::wasapi::request::{self, Flagged};
use crate::wasapi::stream::{Area, Pace, Stream, frames_for};

/// AUDCLNT_E_ALREADY_INITIALIZED。
const ALREADY_INITIALIZED: u32 = 0x8889_0002;
/// E_OUTOFMEMORY。
const E_OUTOFMEMORY: u32 = 0x8007_000e;
/// 掛け算の溢れ (HRESULT_FROM_WIN32(ERROR_ARITHMETIC_OVERFLOW))。
const ARITHMETIC_OVERFLOW: u32 = 0x8007_0216;

/// Initialize の引数 (周期の 2 語は使わない)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Request {
    /// 共有モードの番号。
    pub mode: u32,
    /// 旗。
    pub flags: u32,
    /// 区画の長さの下の語。
    pub length_low: u32,
    /// 区画の長さの上の語。
    pub length_high: u32,
    /// 形式の番地。
    pub format: u32,
    /// セッションの番地。
    pub session: u32,
}

/// 確保を頼んだ流れの作り方。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Plan {
    /// フレームの形。
    pub layout: Layout,
    /// 装置が取る速さ。
    pub pace: Pace,
    /// 周波数。
    pub rate: u32,
    /// 区画のフレームの数。
    pub frames: u32,
    /// 知らせのイベントを使うか。
    pub evented: bool,
    /// セッションの GUID。
    pub session: [u8; 16],
}

operation!(
    /// IAudioClient::Initialize。
    Initialize, (ComObject, ValueType, Flags, LargeInteger, LargeInteger, Va, Va), initialize
);

fn initialize(state: Endpoints<'_>, (this, mode, flags, length, _, format, session): (ComObject, ValueType, Flags, LargeInteger, LargeInteger, Va, Va)) -> Result<Step<Wanting, Pending>, Halt> {
    let client = client(&state, this.0)?;
    let Halves { low: length_low, high: length_high } = Halves::of(length.0);
    let request = Request { mode: mode.0, flags: flags.0, length_low, length_high, format: format.get(), session: session.get() };
    caught(state, client, Then::Prepare { client, request })
}

/// 用意の受け付け。形式を確かめて、区画の確保を頼む。
pub(super) fn prepare(mut state: Endpoints<'_>, client: u32, request: Request) -> Result<Step<Wanting, Pending>, Halt> {
    if let Some(stream) = state.audio.streams.get_mut(&client) {
        stream.refused_again = true;
        return Ok(done(ALREADY_INITIALIZED));
    }
    match (request.mode, request.format) {
        (EXCLUSIVE, _) => return Err(Halt::Refused(AudioCase::Exclusive.into())),
        (2.., _) => return Ok(done(E_INVALIDARG)),
        (_, 0) => return Ok(done(E_POINTER)),
        _ => {}
    }
    let (evented, converting) = match request::flags(request.flags) {
        Flagged::Accepted { evented, converting } => (evented, converting),
        Flagged::Refused(code) => return Ok(done(code)),
        Flagged::Unmeasured => return Err(Halt::Refused(AudioCase::Initialize.into())),
    };
    let chosen = state.audio.chosen.get(&client).copied().absent_default(Absent::Unset);
    if let Some(code) = request::unplayable(chosen) {
        return Ok(done(code));
    }
    let session = match request.session {
        0 => [0; 16],
        at => refuse_fault(state.guest.read::<16>(Va::new(at)), AudioCase::UnreadableArgument)?,
    };
    let shape = read_format(&mut state.guest, Va::new(request.format))?;
    let (layout, pace) = if let Some(quality) = converting {
        match shape.converted() {
            Converted::Accepted { layout, rate } => (layout, Pace::Converting { rate, quality, periods: 0 }),
            Converted::Refused(code) => return Ok(done(code)),
            Converted::Unmeasured => return Err(Halt::Refused(AudioCase::Format.into())),
        }
    } else {
        match shape.verdict().map_err(|_| Halt::Refused(AudioCase::Format.into()))? {
            Verdict::Accepted(sample) => (Layout::mixed(sample), Pace::Device),
            Verdict::Different => return Ok(done(UNSUPPORTED_FORMAT)),
            Verdict::Broken => return Ok(done(E_INVALIDARG)),
        }
    };
    let length = Halves { low: request.length_low, high: request.length_high }.joined();
    if request::negative(length) {
        return Ok(done(E_INVALIDARG));
    }
    let (rate, frames) = match pace {
        Pace::Device => (RATE, frames_for(length)),
        Pace::Converting { rate, quality, .. } => (rate, convert::frames(length, rate, quality).ok_or(Halt::Refused(AudioCase::Initialize.into()))?),
    };
    // バイト数が 32 ビットに収まらない区画は、掛け算の溢れの番号で断る (guest/wasapiflags.golden)。
    let Some((frames, bytes)) = u32::try_from(frames).ok().and_then(|frames| Some((frames, layout.bytes(frames)?))) else {
        return Ok(done(ARITHMETIC_OVERFLOW));
    };
    Ok(Step::Ask(Wanting::Pages(bytes), Pending::Paged { client, plan: Plan { layout, pace, rate, frames, evented, session } }))
}

/// 区画 `base` (取れなければ 0) を持つ流れを作り、ホストに開くことを頼む。
pub(super) fn paged(state: Endpoints<'_>, client: u32, plan: Plan, base: u32) -> Step<Wanting, Pending> {
    if base == 0 {
        return done(E_OUTOFMEMORY);
    }
    let mut stream = Stream::new(plan.layout, Area { frames: plan.frames, base });
    stream.evented = plan.evented;
    stream.pace = plan.pace;
    stream.retime(plan.rate);
    stream.session = plan.session;
    stream.master = state.audio.sessions.get(&plan.session).copied().absent_default(Absent::Unset);
    state.audio.streams.insert(client, stream);
    let first = !core::mem::replace(&mut state.audio.prepared, true);
    Step::Ask(Wanting::Open { client, rate: plan.rate, channels: plan.layout.channels }, Pending::Opened { first })
}

/// 流れを開いた後の答え。プロセスで初めの用意なら最後のエラーは 0。
pub(super) const fn opened(first: bool) -> Step<Wanting, Pending> {
    Step::Done(if first { Answer::fail(WinError::SUCCESS, S_OK) } else { Answer::new(S_OK) })
}

#[cfg(test)]
mod tests;
