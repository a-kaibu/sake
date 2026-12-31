//! 控えて流れに書く側 (`CoMarshalInterface`・`CoMarshalInterThreadInterfaceInStream`)。

use sake_num::guid;
use sake_winapi::args::{Flags, ValueType};
use sake_winapi::guest::Va;
use sake_winapi::invoke::{Returned, Slot};
use sake_winapi::portable::WordOut;
use sake_winapi::step::{Halt, Step};

use super::super::{Export, Face, Objref, Proxy, proxy};
use crate::registry::Errand;
use super::{Flow, Job, NOT_INITIALIZED, Next, call, finish, home, marshalling, mismatched, own_stream, release_all, stream};
use crate::cases::Ole32Case;
use crate::classobj::calls::refused;
use crate::guid::Clsid;
use crate::guid::calls::{E_INVALIDARG, S_OK, read_guid};
use crate::out::give_pointer;
use crate::registry::{Done, Registry, StreamAsk, StreamTold};
use crate::request::Told;

/// E_NOINTERFACE。
const E_NOINTERFACE: u32 = 0x8000_4002;
/// E_UNEXPECTED。
const E_UNEXPECTED: u32 = 0x8000_FFFF;
/// REGDB_E_IIDNOTREG。
const REGDB_E_IIDNOTREG: u32 = 0x8004_0155;
/// MSHLFLAGS の、測った値の終わり。
const MEASURED_FLAGS: u32 = 6;
/// MSHLFLAGS の、引数の誤りになると測った値の始め。
const BAD_FLAGS: u32 = 0x100;
/// MSHCTX_CROSSCTX の次 (E_UNEXPECTED と測った値)。
const AFTER_CONTEXTS: u32 = 5;
/// 引数の誤りと測った文脈。
const BAD_CONTEXT: u32 = 100;
/// OBJREF の番地の列より前の大きさ。
const BEFORE_ADDRESSES: usize = 64;
/// MSHCTX_INPROC。
const IN_PROCESS: u32 = 3;
/// IID_IUnknown。
const IID_UNKNOWN: Clsid = guid(0x00000000_0000_0000_C000_000000000046);
/// IID_IMarshal。
const IID_MARSHAL: Clsid = guid(0x00000003_0000_0000_C000_000000000046);

/// `object` に口 `iid` を尋ねる。IID と書き戻し先を自分の場所で渡す。
fn ask(state: &mut Registry<'_>, object: u32, iid: Clsid, next: Next) -> Result<Flow, Halt> {
    Ok(Step::Ask(Errand::Plain(state.query(object, iid)?), next))
}

/// [`ask`] の答えの口。断られたか、口が書かれなければ `None`。
fn face(done: Done) -> Result<Option<u32>, Halt> {
    let Done::Plain(Told::Returned(Returned { value, blocks })) = done else { return Err(mismatched()) };
    if value.cast_signed() < 0 {
        return Ok(None);
    }
    Ok(blocks.get(1).and_then(|bytes| bytes.first_chunk::<4>()).copied().map(u32::from_le_bytes))
}

/// CoMarshalInterface の引数。
type Marshaling = (Va, Va, Va, ValueType, Va, Flags);

fn marshal(state: &mut Registry<'_>, (into, iid, object, context, reserved, flags): Marshaling) -> Result<Flow, Halt> {
    let Some(home) = home(state)? else { return Ok(NOT_INITIALIZED) };
    if into.get() == 0 || object.get() == 0 || flags.0 >= BAD_FLAGS || context.0 == BAD_CONTEXT {
        return Ok(finish(E_INVALIDARG));
    }
    if reserved.get() != 0 || !matches!(context.0, 0 | 1 | IN_PROCESS | AFTER_CONTEXTS) || flags.0 >= MEASURED_FLAGS {
        return Err(refused(Ole32Case::MarshalArguments));
    }
    own_stream(state, into)?;
    let iid = read_guid(&mut state.guest, iid)?;
    if context.0 == AFTER_CONTEXTS {
        // 存在しない文脈は、番地の列の前まで書いてから失敗する。参照は持たない。
        let mut bytes = Objref { iid, flags: flags.0, stub: 0 }.bytes();
        bytes.truncate(BEFORE_ADDRESSES);
        return Ok(stream(StreamAsk::Write { stream: into, bytes }, Next::Releasing { rest: Vec::new(), answer: E_UNEXPECTED }));
    }
    let job = Job { object: object.get(), iid, flags: flags.0, stream: into, out: None, home };
    ask(state, job.object, IID_MARSHAL, Next::AskedMarshal(job))
}

marshalling!(
    /// `CoMarshalInterface(流れ, IID, オブジェクト, 文脈, 予約, 旗)`。
    ///
    /// # 契約
    /// - 拒む: 予約の引数、測っていない文脈と旗、ole32 の流れでない流れ、IMarshal を持つか IUnknown を断るオブジェクト、測っていない IID の代理は `Unsupported`
    /// - 後: 初期化していないと CO_E_NOTINITIALIZED、NULL と誤った旗は E_INVALIDARG。他はオブジェクトの関数を呼んで控える @test(sake::guests comarshal::the_default_host_matches_windows)
    CoMarshalInterface(Va, Va, Va, ValueType, Va, Flags), marshal
);

fn marshal_between_threads(state: &mut Registry<'_>, (iid, object, out): (Va, Va, WordOut)) -> Result<Flow, Halt> {
    let Some(home) = home(state)? else { return Ok(NOT_INITIALIZED) };
    if out.at().get() == 0 || object.get() == 0 {
        return Ok(finish(E_INVALIDARG));
    }
    give_pointer(&mut state.guest, out, 0)?;
    let iid = read_guid(&mut state.guest, iid)?;
    Ok(stream(StreamAsk::Open, Next::Opened(Job { object: object.get(), iid, flags: 0, stream: Va::new(0), out: Some(out), home })))
}

marshalling!(
    /// `CoMarshalInterThreadInterfaceInStream(IID, オブジェクト, 流れの出力先)`。
    ///
    /// # 契約
    /// - 拒む: 書けない出力先と、[`CoMarshalInterface`] の拒むオブジェクトと IID は `Unsupported`
    /// - 後: 初期化していないと CO_E_NOTINITIALIZED、NULL は E_INVALIDARG。他は流れを作り、普通の旗で控える @test(sake::guests comarshal::the_default_host_matches_windows)
    CoMarshalInterThreadInterfaceInStream(Va, Va, WordOut), marshal_between_threads
);

/// 流れを作った後: IMarshal を尋ねる。
pub(super) fn opened(state: &mut Registry<'_>, job: Job, done: Done) -> Result<Flow, Halt> {
    let Done::Stream(StreamTold::Opened(stream)) = done else { return Err(mismatched()) };
    ask(state, job.object, IID_MARSHAL, Next::AskedMarshal(Job { stream, ..job }))
}

/// IMarshal を尋ねた後: 持たなければ IUnknown を尋ねる。
pub(super) fn asked_marshal(state: &mut Registry<'_>, job: Job, done: Done) -> Result<Flow, Halt> {
    let Done::Plain(Told::Returned(returned)) = done else { return Err(mismatched()) };
    if returned.value.cast_signed() >= 0 {
        return Err(refused(Ole32Case::MarshalCustom));
    }
    ask(state, job.object, IID_UNKNOWN, Next::AskedIdentity(job))
}

/// IUnknown を尋ねた後: 渡す口がほかにあれば、それも尋ねる。
pub(super) fn asked_identity(state: &mut Registry<'_>, job: Job, done: Done) -> Result<Flow, Halt> {
    let Some(identity) = face(done)? else { return Err(refused(Ole32Case::MarshalCustom)) };
    if job.iid == IID_UNKNOWN {
        Ok(commit(state, job, identity, None))
    } else {
        ask(state, job.object, job.iid, Next::AskedFace { job, identity })
    }
}

/// 渡す口を尋ねた後: 代理の登録があれば控える。
pub(super) fn asked_face(state: &mut Registry<'_>, job: Job, identity: u32, done: Done) -> Result<Flow, Halt> {
    let Some(pointer) = face(done)? else { return abandon(state, job, vec![identity], E_NOINTERFACE) };
    match proxy(job.iid) {
        Proxy::Unmeasured => Err(refused(Ole32Case::MarshalProxy)),
        Proxy::Missing => abandon(state, job, vec![identity, pointer], REGDB_E_IIDNOTREG),
        Proxy::Registered => {
            if state.marshals.has_face(job.home, identity, job.iid) {
                return Ok(commit(state, job, identity, Some(pointer)));
            }
            call(state, pointer, Slot::ADD_REF, Vec::new(), Next::Added { job, identity, pointer })
        }
    }
}

/// 口の参照をもう一つ取った後。
pub(super) fn added(state: &mut Registry<'_>, job: Job, identity: u32, pointer: u32) -> Result<Flow, Halt> {
    Ok(commit(state, job, identity, Some(pointer)))
}

/// 途中で止めた仕事の答え。自分で作った流れを放し、参照 `rest` を後ろから返す。
fn abandon(state: &mut Registry<'_>, job: Job, rest: Vec<u32>, answer: u32) -> Result<Flow, Halt> {
    match job.out {
        Some(_) => Ok(stream(StreamAsk::Release(job.stream), Next::Releasing { rest, answer })),
        None => super::release(state, rest, answer),
    }
}

/// 控えて、流れに OBJREF を書く。
fn commit(state: &mut Registry<'_>, job: Job, identity: u32, pointer: Option<u32>) -> Flow {
    let face = pointer.map(|pointer| Face { iid: job.iid, pointer });
    let done = state.marshals.export(Export { home: job.home, identity, face });
    let bytes = Objref { iid: job.iid, flags: job.flags, stub: done.stub }.bytes();
    stream(StreamAsk::Write { stream: job.stream, bytes }, Next::Written { job, spare: done.spare })
}

/// OBJREF を書いた後: 自分で作った流れなら始まりへ戻し、余った参照を返す。
pub(super) fn written(state: &mut Registry<'_>, job: Job, spare: Vec<u32>) -> Result<Flow, Halt> {
    match job.out {
        Some(out) => Ok(stream(StreamAsk::Rewind(job.stream), Next::Rewound { stream: job.stream, out, spare })),
        None => release_all(state, spare, S_OK),
    }
}

/// 作った流れを始まりへ戻した後: 流れを渡す。
pub(super) fn rewound(state: &mut Registry<'_>, stream: Va, out: WordOut, spare: Vec<u32>) -> Result<Flow, Halt> {
    give_pointer(&mut state.guest, out, stream.get())?;
    release_all(state, spare, S_OK)
}
