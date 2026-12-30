//! クラスのオブジェクトの関数を呼んだ後の続き。

use sake_core::end::Broken;
use sake_num::{Absent, OrAbsent as _, guid};
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::invoke::{Argument, Returned, Slot};
use sake_winapi::step::{Answer, Halt, Step};

use super::super::{After, Instance, Next, Revocation, Wanted};
use super::{Flow, refused};
use crate::cases::Ole32Case;
use crate::guid::Clsid;
use crate::guid::calls::{E_INVALIDARG, S_OK};
use crate::registry::Registry;
use crate::request::Told;

/// IID_IUnknown。
const IID_UNKNOWN: Clsid = guid(0x00000000_0000_0000_C000_000000000046);
/// IID_IMarshal。
const IID_MARSHAL: Clsid = guid(0x00000003_0000_0000_C000_000000000046);
/// IID_IClassFactory。
const IID_CLASS_FACTORY: Clsid = guid(0x00000001_0000_0000_C000_000000000046);
/// REGCLS_AGILE のときに最初に尋ねる口 {334D391F-0E79-3B15-C9FF-EAC65DD07C42}。
const IID_AGILE: Clsid = [0x1F, 0x39, 0x4D, 0x33, 0x79, 0x0E, 0x15, 0x3B, 0xC9, 0xFF, 0xEA, 0xC6, 0x5D, 0xD0, 0x7C, 0x42];

/// `object` の表の `slot` 番目を `rest` で呼び、`next` へ進む。
fn call(state: &mut Registry<'_>, object: u32, slot: Slot, rest: Vec<Argument>, next: Next) -> Result<Flow, Halt> {
    Ok(Step::Ask(state.method(object, slot, rest)?, next))
}

/// `iid` の 16 バイトを渡し、書き戻しを読む場所に口を書かせて尋ねる。
fn probe(state: &mut Registry<'_>, object: u32, iid: Clsid, next: Next) -> Result<Flow, Halt> {
    call(state, object, Slot::QUERY_INTERFACE, vec![Argument::Block(iid.to_vec()), Argument::Block(vec![0; 4])], next)
}

/// `object` を Release して `next` へ進む。
fn release(state: &mut Registry<'_>, object: u32, next: Next) -> Result<Flow, Halt> {
    call(state, object, Slot::RELEASE, Vec::new(), next)
}

/// 登録の旗が REGCLS_AGILE のときの最初の呼び出し。
pub(super) fn agile(state: &mut Registry<'_>, object: u32) -> Result<Flow, Halt> {
    probe(state, object, IID_AGILE, Next::Agile { object, marshal: false })
}

/// 取り消しの最初の呼び出し。
pub(crate) fn revoke(state: &mut Registry<'_>, revocation: Box<Revocation>) -> Result<Flow, Halt> {
    probe(state, revocation.object, IID_MARSHAL, Next::Marshals(revocation))
}

/// 残り `later` の後ろの一つを取り消す。残りが無ければ `after` をする。
fn following(state: &mut Registry<'_>, mut later: Vec<u32>, after: After) -> Result<Flow, Halt> {
    match (later.pop(), after) {
        (Some(object), _) => revoke(state, Box::new(Revocation { object, later, after })),
        (None, After::Answer) => Ok(Step::Done(Answer::new(S_OK))),
        (None, After::LetGo) => match state.errors.abandon(state.thread) {
            Some(object) => release(state, object, Next::LetGo),
            None => Ok(Step::Done(Answer::new(0))),
        },
    }
}

/// 終わるアパートメントの参照 `rest` を後ろから Release し、尽きればこのスレッドの残る登録を新しいものから取り消して、エラーの情報を
/// 手放す。
///
/// # Errors
///
/// ほかのスレッドが COM を初期化したままで登録が残る終わり (どの登録が残るか測っていない) は扱わない。
pub(crate) fn disconnect(state: &mut Registry<'_>, mut rest: Vec<u32>, last: bool) -> Result<Flow, Halt> {
    if let Some(target) = rest.pop() {
        return release(state, target, Next::Disconnected { rest, last });
    }
    if state.classes.table.is_empty() || state.classes.owner != Some(state.thread) {
        return following(state, Vec::new(), After::LetGo);
    }
    if !last {
        return Err(refused(Ole32Case::ClassOtherThread));
    }
    let mut later = state.classes.table.drain();
    later.reverse();
    following(state, later, After::LetGo)
}

/// 取り出しを終える: 最後のエラーを置いて `answer` を返す。
const fn finish(answer: u32) -> Flow {
    Step::Done(Answer::fail(WinError::SXS_KEY_NOT_FOUND, answer))
}

/// オブジェクトの関数が戻った後の一手。
///
/// # Errors
///
/// 測っていない答え (IMarshal を持つ、IUnknown を断る、REGCLS_AGILE の口を持つ) は扱わない。
pub(crate) fn returned(state: &mut Registry<'_>, next: Next, told: Told) -> Result<Flow, Halt> {
    let Told::Returned(Returned { value, blocks }) = told else {
        return Err(Halt::Broken(Broken::State("オブジェクトの関数の続きに、別の頼みの済み方が届いた")));
    };
    let accepted = value.cast_signed() >= 0;
    let written = blocks.get(1).and_then(|bytes| <[u8; 4]>::try_from(bytes.as_slice()).ok()).map(u32::from_le_bytes);
    let pointer = written.absent(Absent::PastEnd, 0);
    match next {
        Next::Registered => Ok(Step::Done(Answer::new(S_OK))),
        Next::LetGo => Ok(Step::Done(Answer::new(0))),
        Next::Held { object, wanted } => held(state, object, wanted),
        Next::Asked { object, instance } => release(state, object, Next::Gotten { answer: value, factory: pointer, instance }),
        Next::Gotten { answer, factory, instance } => gotten(state, answer, factory, instance),
        Next::Finished { answer } => Ok(finish(answer)),
        Next::Made { factory } => release(state, factory, Next::Finished { answer: value }),
        Next::Agile { object, marshal } => refused_agile(state, object, marshal, accepted),
        Next::Marshals(revocation) => {
            if accepted {
                return Err(refused(Ole32Case::ClassMarshals));
            }
            probe(state, revocation.object, IID_UNKNOWN, Next::Identity(revocation))
        }
        Next::Identity(revocation) => {
            if !accepted {
                return Err(refused(Ole32Case::ClassMarshals));
            }
            release(state, pointer, Next::Unasked(revocation))
        }
        Next::Unasked(revocation) => release(state, revocation.object, Next::Dropped(revocation)),
        Next::Dropped(revocation) => dropped(state, *revocation),
        Next::Disconnected { rest, last } => disconnect(state, rest, last),
    }
}

/// REGCLS_AGILE の登録で口を断られた後: 次に IMarshal を尋ね、それも断られたら E_INVALIDARG。`marshal` は IMarshal を尋ねたか、
/// `accepted` は口があったか。
fn refused_agile(state: &mut Registry<'_>, object: u32, marshal: bool, accepted: bool) -> Result<Flow, Halt> {
    if accepted {
        return Err(refused(Ole32Case::ClassAgile));
    }
    if marshal {
        return Ok(Step::Done(Answer::new(E_INVALIDARG)));
    }
    probe(state, object, IID_MARSHAL, Next::Agile { object, marshal: true })
}

/// 口を尋ねた後の Release が戻った後: 尋ねたのが CoCreateInstance で、口があれば、その口で作る。
fn gotten(state: &mut Registry<'_>, answer: u32, factory: u32, instance: Option<Instance>) -> Result<Flow, Halt> {
    match instance {
        Some(Instance { iid, out }) if answer.cast_signed() >= 0 => {
            let rest = [0, iid.get(), out.get()].map(Argument::Value).to_vec();
            call(state, factory, Slot::CREATE_INSTANCE, rest, Next::Made { factory })
        }
        Some(_) | None => Ok(finish(answer)),
    }
}

/// 一つを取り消し終えた後。
fn dropped(state: &mut Registry<'_>, Revocation { later, after, object: _ }: Revocation) -> Result<Flow, Halt> {
    following(state, later, after)
}

/// AddRef した後: CoGetClassObject は呼んだ人の IID と出力先で、CoCreateInstance は IClassFactory を自分の場所へ尋ねる。
fn held(state: &mut Registry<'_>, object: u32, wanted: Wanted) -> Result<Flow, Halt> {
    match wanted {
        Wanted::Instance(instance) => probe(state, object, IID_CLASS_FACTORY, Next::Asked { object, instance: Some(instance) }),
        Wanted::Object(Instance { iid, out }) => {
            let rest = [iid, out].map(|at: Va| Argument::Value(at.get())).to_vec();
            call(state, object, Slot::QUERY_INTERFACE, rest, Next::Asked { object, instance: None })
        }
    }
}
