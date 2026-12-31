//! 流れの控えを読んで取り出すか放す側 (`CoUnmarshalInterface`・`CoGetInterfaceAndReleaseStream`・`CoReleaseMarshalData`)。

use sake_winapi::guest::Va;
use sake_winapi::invoke::{Argument, Slot};
use sake_winapi::portable::WordOut;
use sake_winapi::step::Halt;

use super::super::{HEAD, HEAD_BYTES, Mark, OBJREF, Objref, REST_BYTES};
use super::{Flow, NOT_INITIALIZED, Next, Purpose, Taking, call, finish, home, marshalling, mismatched, own_stream, release_all, stream};
use crate::cases::Ole32Case;
use crate::classobj::calls::refused;
use crate::guid::calls::{E_INVALIDARG, S_OK};
use crate::out::give_pointer;
use crate::registry::{Done, Registry, StreamAsk, StreamTold};
use crate::request::Told;

/// CO_E_OBJNOTCONNECTED。
const CO_E_OBJNOTCONNECTED: u32 = 0x8004_01FD;
/// STG_E_READFAULT。
const STG_E_READFAULT: u32 = 0x8003_001E;
/// RPC_E_INVALID_OBJREF。
const RPC_E_INVALID_OBJREF: u32 = 0x8001_011D;

/// 流れ `from` から控えを読み始め、読んだら `purpose` をする。
fn read(state: &Registry<'_>, from: Va, home: super::Home, purpose: Purpose) -> Result<Flow, Halt> {
    own_stream(state, from)?;
    Ok(stream(StreamAsk::Read { stream: from, count: HEAD_BYTES }, Next::Head(Taking { stream: from, home, purpose })))
}

/// 取り出しを始める。`release` なら読んだ流れを放す。
fn fetch(state: &mut Registry<'_>, (from, iid, out): (Va, Va, WordOut), release: bool) -> Result<Flow, Halt> {
    let Some(home) = home(state)? else { return Ok(NOT_INITIALIZED) };
    if from.get() == 0 || out.at().get() == 0 {
        return Ok(finish(E_INVALIDARG));
    }
    give_pointer(&mut state.guest, out, 0)?;
    read(state, from, home, Purpose::Fetch { iid, out, release })
}

fn unmarshal(state: &mut Registry<'_>, args: (Va, Va, WordOut)) -> Result<Flow, Halt> {
    fetch(state, args, false)
}

marshalling!(
    /// `CoUnmarshalInterface(流れ, IID, 出力先)`。
    ///
    /// # 契約
    /// - 拒む: ole32 の流れでない流れ、ほかのアパートメントの控えは `Unsupported`
    /// - 後: 控えがあれば IID の口を尋ね、無ければ CO_E_OBJNOTCONNECTED。先頭の [`HEAD`] バイトが足りなければ STG_E_READFAULT、標準の OBJREF でなければ RPC_E_INVALID_OBJREF @test(sake::guests comarshal::the_default_host_matches_windows)
    CoUnmarshalInterface(Va, Va, WordOut), unmarshal
);

fn unmarshal_once(state: &mut Registry<'_>, args: (Va, Va, WordOut)) -> Result<Flow, Halt> {
    fetch(state, args, true)
}

marshalling!(
    /// `CoGetInterfaceAndReleaseStream(流れ, IID, 出力先)`。
    ///
    /// # 契約
    /// - 後: [`CoUnmarshalInterface`] と同じに取り出し、読んだ流れを放す @test(sake::guests comarshal::the_default_host_matches_windows)
    CoGetInterfaceAndReleaseStream(Va, Va, WordOut), unmarshal_once
);

fn discard(state: &Registry<'_>, (from,): (Va,)) -> Result<Flow, Halt> {
    let Some(home) = home(state)? else { return Ok(NOT_INITIALIZED) };
    if from.get() == 0 {
        return Ok(finish(E_INVALIDARG));
    }
    read(state, from, home, Purpose::Discard)
}

marshalling!(
    /// `CoReleaseMarshalData(流れ)`。
    ///
    /// # 契約
    /// - 拒む: ole32 の流れでない流れ、ほかのアパートメントの控えは `Unsupported`
    /// - 後: 控えの数を一つ減らして S_OK。控えが無くても S_OK @test(sake::guests comarshal::the_default_host_matches_windows)
    CoReleaseMarshalData(Va), discard
);

/// OBJREF の先頭を読んだ後: 標準の OBJREF なら残りを読む。
pub(super) fn head(state: &mut Registry<'_>, taking: Taking, done: Done) -> Result<Flow, Halt> {
    let Done::Stream(StreamTold::Read(head)) = done else { return Err(mismatched()) };
    if head.len() < HEAD {
        return finished_reading(state, taking, Err(STG_E_READFAULT));
    }
    if !Objref::is_standard(&head) {
        return finished_reading(state, taking, Err(RPC_E_INVALID_OBJREF));
    }
    Ok(stream(StreamAsk::Read { stream: taking.stream, count: REST_BYTES }, Next::Rest { taking, head }))
}

/// OBJREF の残りを読んだ後。
pub(super) fn rest(state: &mut Registry<'_>, taking: Taking, mut bytes: Vec<u8>, done: Done) -> Result<Flow, Halt> {
    let Done::Stream(StreamTold::Read(rest)) = done else { return Err(mismatched()) };
    bytes.extend(rest);
    let mark = if bytes.len() == OBJREF { Objref::parse(&bytes) } else { None };
    finished_reading(state, taking, mark.ok_or(STG_E_READFAULT))
}

/// 控えを読み終えた: 流れを放す取り出しなら放す。
fn finished_reading(state: &mut Registry<'_>, taking: Taking, mark: Result<Mark, u32>) -> Result<Flow, Halt> {
    if let Purpose::Fetch { release: true, .. } = taking.purpose {
        return Ok(stream(StreamAsk::Release(taking.stream), Next::Dropped { taking, mark }));
    }
    concluded(state, taking, mark)
}

/// 読んだ控えを使う。
pub(super) fn concluded(state: &mut Registry<'_>, taking: Taking, mark: Result<Mark, u32>) -> Result<Flow, Halt> {
    let mark = match mark {
        Ok(mark) => mark,
        Err(answer) => return Ok(finish(answer)),
    };
    let identity = match state.marshals.stub(mark.stub) {
        Some(stub) if stub.home != taking.home => return Err(refused(Ole32Case::MarshalCrossApartment)),
        Some(stub) => Some(stub.identity),
        None => None,
    };
    match taking.purpose {
        Purpose::Discard => {
            let gone = state.marshals.release(mark.stub);
            release_all(state, gone, S_OK)
        }
        Purpose::Fetch { iid, out, release: _ } => match identity {
            Some(identity) => call(state, identity, Slot::QUERY_INTERFACE, vec![Argument::Value(iid.get()), Argument::Value(out.at().get())], Next::Unmarshaled(mark)),
            None => Ok(finish(CO_E_OBJNOTCONNECTED)),
        },
    }
}

/// 取り出しの QueryInterface が戻った後: 普通の旗の受け渡しなら控えの数を減らす。
pub(super) fn unmarshaled(state: &mut Registry<'_>, mark: Mark, done: Done) -> Result<Flow, Halt> {
    let Done::Plain(Told::Returned(returned)) = done else { return Err(mismatched()) };
    let gone = state.marshals.consume(mark);
    release_all(state, gone, returned.value)
}
