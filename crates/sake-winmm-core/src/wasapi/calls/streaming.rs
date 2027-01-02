//! IAudioClient の流れを読み、捨てる方法。装置を今まで進め、取ったフレームをホストへ渡してから答える。

use sake_save::Save;
use sake_winapi::args::ComObject;
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::portable::WordOut;
use sake_winapi::step::{Answer, Halt, Operation, Step};

use super::services::serve;
use super::enumeration::done;
use super::pending::{operation, Pending, resumed};
use super::control::{begin, halt};
use super::formats::client;
use super::prepare::{Request, prepare};
use super::render::{give_back, lend};
use super::{E_POINTER, Endpoints, S_OK, Wanting, put};
use crate::wasapi::stream::Stream;

/// AUDCLNT_E_NOT_INITIALIZED。
pub(super) const NOT_INITIALIZED: u32 = 0x8889_0001;
/// AUDCLNT_E_DEVICE_INVALIDATED (二度目の Initialize を断った後の GetStreamLatency)。
const DEVICE_INVALIDATED: u32 = 0x8889_0004;
/// AUDCLNT_E_NOT_STOPPED。
const NOT_STOPPED: u32 = 0x8889_0005;
/// AUDCLNT_E_BUFFER_OPERATION_PENDING。
const OPERATION_PENDING: u32 = 0x8889_000B;

/// 流れから読む値。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Query {
    /// 区画のフレームの数。
    BufferSize,
    /// 遅れ。
    Latency,
    /// 溜まっているフレームの数。
    Padding,
}

/// 装置を進めた後にすること。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Then {
    /// クライアント `client` の流れの値を `out` へ書く。
    Tell {
        /// クライアント。
        client: u32,
        /// 出力先。
        out: u32,
        /// 値。
        query: Query,
    },
    /// クライアント `client` の溜まりを捨てる。
    Reset {
        /// クライアント。
        client: u32,
    },
    /// クライアント `client` を鳴らし始める。
    Start {
        /// クライアント。
        client: u32,
    },
    /// クライアント `client` を止める。
    Stop {
        /// クライアント。
        client: u32,
    },
    /// クライアント `client` を用意する。
    Prepare {
        /// クライアント。
        client: u32,
        /// 引数。
        request: Request,
    },
    /// クライアント `client` のサービスを渡す。
    Service {
        /// クライアント。
        client: u32,
        /// IID の番地。
        iid: u32,
        /// 出力先。
        out: WordOut,
    },
    /// クライアント `client` の区画を貸す。
    Lend {
        /// クライアント。
        client: u32,
        /// 借りるフレームの数。
        frames: u32,
        /// 出力先。
        out: WordOut,
    },
    /// クライアント `client` の区画を返す。
    Return {
        /// クライアント。
        client: u32,
        /// 返すフレームの数。
        frames: u32,
        /// 旗。
        flags: u32,
    },
}

operation!(
    /// IAudioClient::GetBufferSize。
    GetBufferSize, (ComObject, Va), get_buffer_size
);
operation!(
    /// IAudioClient::GetStreamLatency。
    GetStreamLatency, (ComObject, Va), get_stream_latency
);
operation!(
    /// IAudioClient::GetCurrentPadding。
    GetCurrentPadding, (ComObject, Va), get_current_padding
);
operation!(
    /// IAudioClient::Reset。
    Reset, (ComObject,), reset
);

fn get_buffer_size(state: Endpoints<'_>, (this, out): (ComObject, Va)) -> Result<Step<Wanting, Pending>, Halt> {
    tell(state, this.0, out, Query::BufferSize)
}

fn get_stream_latency(state: Endpoints<'_>, (this, out): (ComObject, Va)) -> Result<Step<Wanting, Pending>, Halt> {
    tell(state, this.0, out, Query::Latency)
}

fn get_current_padding(state: Endpoints<'_>, (this, out): (ComObject, Va)) -> Result<Step<Wanting, Pending>, Halt> {
    tell(state, this.0, out, Query::Padding)
}

fn tell(state: Endpoints<'_>, this: u32, out: Va, query: Query) -> Result<Step<Wanting, Pending>, Halt> {
    let client = client(&state, this)?;
    caught(state, client, Then::Tell { client, out: out.get(), query })
}

fn reset(state: Endpoints<'_>, (this,): (ComObject,)) -> Result<Step<Wanting, Pending>, Halt> {
    let client = client(&state, this.0)?;
    caught(state, client, Then::Reset { client })
}

/// クライアント `client` の装置を今まで進め、取ったフレームがあれば渡すことを頼んでから `then` をする。
pub(super) fn caught(state: Endpoints<'_>, client: u32, then: Then) -> Result<Step<Wanting, Pending>, Halt> {
    let now = state.now;
    match state.audio.streams.get_mut(&client).and_then(|stream| stream.settle(now)) {
        Some(bytes) => Ok(Step::Ask(Wanting::Play { client, at: now, bytes }, Pending::Caught { then })),
        None => after(state, then),
    }
}

/// 装置を進めた後の残りをする。
pub(super) fn after(mut state: Endpoints<'_>, then: Then) -> Result<Step<Wanting, Pending>, Halt> {
    match then {
        Then::Tell { client, out, query } => {
            let Some(stream) = state.audio.streams.get(&client) else { return Ok(done(NOT_INITIALIZED)) };
            if out == 0 {
                return Ok(done(E_POINTER));
            }
            let bytes = match value(stream, query) {
                Ok(bytes) => bytes,
                Err(refused) => return Ok(done(refused)),
            };
            put(&mut state.guest, Va::new(out), &bytes)?;
            Ok(done(S_OK))
        }
        Then::Reset { client } => Ok(cleared(state, client)),
        Then::Start { client } => Ok(begin(state, client)),
        Then::Stop { client } => Ok(halt(state, client)),
        Then::Prepare { client, request } => prepare(state, client, request),
        Then::Service { client, iid, out } => serve(state, client, Va::new(iid), out),
        Then::Lend { client, frames, out } => lend(state, client, frames, out),
        Then::Return { client, frames, flags } => give_back(state, client, frames, flags),
    }
}

/// 流れ `stream` の値 `query` のバイト。答えられなければ HRESULT。
fn value(stream: &Stream, query: Query) -> Result<Vec<u8>, u32> {
    match query {
        Query::BufferSize => Ok(stream.frames.to_le_bytes().to_vec()),
        Query::Latency if stream.refused_again => Err(DEVICE_INVALIDATED),
        Query::Latency => Ok(vec![0; 8]),
        Query::Padding => Ok(stream.queued().to_le_bytes().to_vec()),
    }
}

/// クライアント `client` の溜まりを捨てる。区画を貸してある間の失敗は、プロセスで初めなら最後のエラーを 0 にする。
fn cleared(state: Endpoints<'_>, client: u32) -> Step<Wanting, Pending> {
    let Some(stream) = state.audio.streams.get_mut(&client) else { return done(NOT_INITIALIZED) };
    if stream.is_running() {
        return done(NOT_STOPPED);
    }
    if stream.is_lent() {
        return if core::mem::replace(&mut state.audio.pending, true) { done(OPERATION_PENDING) } else { Step::Done(Answer::fail(WinError::SUCCESS, OPERATION_PENDING)) };
    }
    stream.clear();
    done(S_OK)
}

#[cfg(test)]
mod tests;
