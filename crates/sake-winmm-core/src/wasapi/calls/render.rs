//! IAudioRenderClient の入れ物を貸して返す方法。装置を今まで進めてから貸し借りする。

use sake_core::end::Broken;
use sake_num::host_len;
use sake_winapi::args::{ComObject, DataLength, Flags};
use sake_winapi::guest::Va;
use sake_winapi::portable::WordOut;
use sake_winapi::step::{Halt, Operation, Step, refuse_fault};

use super::enumeration::done;
use super::pending::{operation, Pending, resumed};
use super::streaming::{Then, caught};
use super::{AudioCase, E_INVALIDARG, E_POINTER, Endpoints, S_OK, Wanting, give, refused, thing};
use crate::wasapi::objects::Thing;
use crate::wasapi::stream::{Lent, Returned, Stream};

/// AUDCLNT_E_BUFFER_TOO_LARGE。
const BUFFER_TOO_LARGE: u32 = 0x8889_0006;
/// AUDCLNT_E_OUT_OF_ORDER。
const OUT_OF_ORDER: u32 = 0x8889_0007;
/// AUDCLNT_E_INVALID_SIZE。
const INVALID_SIZE: u32 = 0x8889_0009;
/// AUDCLNT_BUFFERFLAGS_SILENT。
const SILENT: u32 = 2;
/// ReleaseBuffer の、E_INVALIDARG になる旗。
const BAD_FLAG: u32 = 4;

operation!(
    /// IAudioRenderClient::GetBuffer。
    GetBuffer, (ComObject, DataLength, WordOut), get_buffer
);
operation!(
    /// IAudioRenderClient::ReleaseBuffer。
    ReleaseBuffer, (ComObject, DataLength, Flags), release_buffer
);

/// 出力の面 `this` を渡したクライアント。
fn rendered(state: &Endpoints<'_>, this: u32) -> Result<u32, Halt> {
    match thing(state.audio, this)? {
        (_, Thing::Render(client)) => Ok(client),
        _ => Err(Halt::Refused(AudioCase::NotObject.into())),
    }
}

fn get_buffer(state: Endpoints<'_>, (this, frames, out): (ComObject, DataLength, WordOut)) -> Result<Step<Wanting, Pending>, Halt> {
    let client = rendered(&state, this.0)?;
    if out.at().get() == 0 {
        return Ok(done(E_POINTER));
    }
    caught(state, client, Then::Lend { client, frames: frames.0, out })
}

fn release_buffer(state: Endpoints<'_>, (this, frames, flags): (ComObject, DataLength, Flags)) -> Result<Step<Wanting, Pending>, Halt> {
    let client = rendered(&state, this.0)?;
    if !matches!(flags.0, 0 | SILENT | BAD_FLAG) {
        return Err(Halt::Refused(AudioCase::ReleaseFlags.into()));
    }
    caught(state, client, Then::Return { client, frames: frames.0, flags: flags.0 })
}

/// クライアント `client` の流れ。
fn lending<'a>(state: &'a mut Endpoints<'_>, client: u32) -> Result<&'a mut Stream, Halt> {
    state.audio.streams.get_mut(&client).ok_or(Halt::Broken(Broken::State("出力の面の流れが無い")))
}

/// 区画を `frames` フレーム貸して、先頭を `out` へ書く。
pub(super) fn lend(mut state: Endpoints<'_>, client: u32, frames: u32, out: WordOut) -> Result<Step<Wanting, Pending>, Halt> {
    let stream = lending(&mut state, client)?;
    let base = stream.base;
    let answer = match stream.borrow(frames) {
        Lent::Already => OUT_OF_ORDER,
        Lent::Nothing => S_OK,
        Lent::TooMany => BUFFER_TOO_LARGE,
        Lent::Whole => {
            give(&mut state.guest, out, base)?;
            return Ok(done(S_OK));
        }
    };
    Ok(done(refused(&mut state.guest, out, answer)?))
}

/// 貸した区画の頭の `frames` フレーム (無音の旗なら無音) を溜まりに足す。
pub(super) fn give_back(mut state: Endpoints<'_>, client: u32, frames: u32, flags: u32) -> Result<Step<Wanting, Pending>, Halt> {
    let now = state.now;
    let stream = lending(&mut state, client)?;
    let frames = match stream.finish(frames, flags != BAD_FLAG) {
        Returned::BadFlags => return Ok(done(E_INVALIDARG)),
        Returned::NotLent => return Ok(done(OUT_OF_ORDER)),
        Returned::TooMany => return Ok(done(INVALID_SIZE)),
        Returned::Taken(frames) => frames,
    };
    let (base, size) = (Va::new(stream.base), stream.layout.bytes(frames).ok_or(Halt::Broken(Broken::State("音の区画の大きさ")))?);
    let bytes = if flags == SILENT { None } else { Some(refuse_fault(state.guest.read_vec(base, host_len(size)), AudioCase::UnreadableArgument)?) };
    lending(&mut state, client)?.append(now, frames, bytes.as_deref());
    Ok(done(S_OK))
}

#[cfg(test)]
mod tests;
