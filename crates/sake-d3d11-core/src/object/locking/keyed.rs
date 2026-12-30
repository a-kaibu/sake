//! IDXGIKeyedMutex::AcquireSync と ReleaseSync。

use kome::ObjectId;
use sake_save::Save;
use sake_winapi::args::{ComObject, Millis};
use sake_winapi::portable::LargeInteger;
use sake_winapi::step::{Halt, Operation, Step};
use sake_winapi::wait::Woken;

use super::{Held, Hold, Locking, Stepped, done};
use crate::cases::D3d11CoreCase;
use crate::lives::Id;
use crate::object::Kind;
use crate::object::binding::outputs::view_of;
use crate::object::child::Child;
use crate::object::lookup::{self, missing};
use crate::object::resources::found;
use crate::object::Acquiring;
use crate::sharing::{Acquired, Mutex};

/// DXGI_ERROR_INVALID_CALL。
const INVALID_CALL: u32 = 0x887A_0001;
/// WAIT_TIMEOUT。
const TIMED_OUT: u32 = 0x102;

/// 共有の資源の錠の方法の途中。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Keyed {
    /// 合図を待つ。
    Making {
        /// 資源の物。
        resource: Id,
        /// 中身を持つ資源。
        root: Id,
        /// 鍵。
        key: u64,
        /// 待つ時間。
        millis: u32,
    },
    /// 渡されるのを待つ。
    Parked,
    /// 合図を消すのを待つ。答えは `answer`。
    Waking {
        /// 答え。
        answer: u32,
    },
    /// 口から外れた物を手放すのを待つ。渡す相手の合図を持つ。
    Dropped {
        /// 次の持ち主の合図。
        wake: Option<ObjectId>,
    },
    /// 次の持ち主の合図が立つのを待つ。
    Set,
}

/// 面 `this` の IDXGIKeyedMutex の、資源の物と中身を持つ資源の番号。
fn keyed_resource(state: &Locking<'_>, this: ComObject) -> Result<(Id, Id), Halt> {
    let (id, root) = found(state.objects, this)?;
    if !matches!(lookup::object_of(state.objects, root)?.kind, Kind::Child(Child::Resource(_))) {
        return Err(Halt::Refused(D3d11CoreCase::NotResource.into()));
    }
    Ok((id, root))
}

/// 待ちが解けた。時間切れまで錠を渡されなければ、待つ者に残っている。
fn woken(state: &mut Locking<'_>) -> Stepped<Keyed> {
    let acquiring = state.acquiring.remove(&state.thread).ok_or_else(|| missing("錠を待っていないスレッドが起きた"))?;
    let root = found_root(state, acquiring.resource);
    let waiting = root.and_then(|root| state.mutexes.get_mut(&root)).is_some_and(|mutex| mutex.forget(state.thread));
    Ok(Step::Ask(Hold::Release(acquiring.wake), Keyed::Waking { answer: if waiting { TIMED_OUT } else { 0 } }))
}

/// 資源の物 `id` がまだあれば、中身を持つ資源。
fn found_root(state: &Locking<'_>, id: Id) -> Option<Id> {
    state.objects.get(id).map(|object| crate::object::resources::root_of(&object.kind, id))
}

/// IDXGIKeyedMutex::AcquireSync。
///
/// # 契約
/// - 拒む: 錠付きの資源でないか、合図を作れない
/// - 後: 空いていて鍵が合えば S_OK。自分が持つなら DXGI_ERROR_INVALID_CALL。他は時間まで待ち、取れなければ WAIT_TIMEOUT @test(sake_d3d11_core::object::locking::tests::a_free_lock_is_taken_once) @test(sake::guests d3d11keyed::the_default_host_matches_windows)
pub struct AcquireSync;

impl Operation for AcquireSync {
    type Args = (ComObject, LargeInteger, Millis);
    type State<'a> = Locking<'a>;
    type Ask = Hold;
    type Next = Keyed;

    fn start(state: Locking<'_>, (this, key, millis): Self::Args) -> Stepped<Keyed> {
        let (id, root) = keyed_resource(&state, this)?;
        let key = key.0;
        if state.mutexes.get_mut(&root).is_none() {
            state.mutexes.insert(root, Mutex::default());
        }
        let mutex = state.mutexes.get_mut(&root).ok_or_else(|| missing("作った錠が無い"))?;
        match mutex.acquire(id, key) {
            Acquired::Taken => done(0),
            Acquired::Again => done(INVALID_CALL),
            Acquired::Busy if millis.0 == 0 => done(TIMED_OUT),
            Acquired::Busy => Ok(Step::Ask(Hold::Create, Keyed::Making { resource: id, root, key, millis: millis.0 })),
        }
    }

    fn resume(mut state: Locking<'_>, next: Keyed, held: Held) -> Stepped<Keyed> {
        match (next, held) {
            (Keyed::Making { resource, root, key, millis }, Held::Made(wake)) => {
                state.acquiring.insert(state.thread, Acquiring { resource, wake });
                state.mutexes.get_mut(&root).ok_or_else(|| missing("待つ錠が無い"))?.wait(state.thread, resource, key);
                Ok(Step::Ask(Hold::Park { signal: wake, millis }, Keyed::Parked))
            }
            (Keyed::Parked, Held::Woken(Woken::Refused)) => Err(Halt::Exhausted(kome::Resource::Objects)),
            (Keyed::Parked, Held::Woken(_)) => woken(&mut state),
            (Keyed::Waking { answer }, Held::Done) => done(answer),
            (Keyed::Making { .. } | Keyed::Parked | Keyed::Waking { .. } | Keyed::Dropped { .. } | Keyed::Set, _) => Err(missing("錠の待ちの続きに合わない知らせ")),
        }
    }
}

/// 資源 `resource` を、装置の直ちの文脈の全ての口から外し、内の参照を手放す物を返す。
fn unbind(state: &mut Locking<'_>, resource: Id) -> Result<Vec<Id>, Halt> {
    let device = state.objects.above(resource, |kind| matches!(kind, Kind::Device(_))).ok_or_else(|| missing("DXGI のオブジェクトの持ち主に装置が無い"))?;
    let context = lookup::object_of(state.objects, device)?.held().first().copied().ok_or_else(|| missing("装置の直ちの文脈が無い"))?;
    let objects: &_ = state.objects;
    let slots = lookup::pipeline(objects, context)?.seeing(|id| view_of(objects, id), resource);
    let mut released = Vec::new();
    for slot in slots {
        released.extend(lookup::pipeline_mut(state.objects, state.discarded, context)?.exchange(slot, None).released);
    }
    Ok(released)
}

/// 次の持ち主がいれば起こす。
const fn pass(wake: Option<ObjectId>) -> Stepped<Keyed> {
    match wake {
        Some(wake) => Ok(Step::Ask(Hold::Set(wake), Keyed::Set)),
        None => done(0),
    }
}

/// IDXGIKeyedMutex::ReleaseSync。
///
/// # 契約
/// - 拒む: 錠付きの資源でないか、口を空にできない
/// - 後: 持たなければ DXGI_ERROR_INVALID_CALL。他は鍵を残して返し、資源を全ての口から外し、同じ鍵を待つ初めの者に渡して起こす @test(sake_d3d11_core::object::locking::tests::a_free_lock_is_taken_once) @test(sake::guests d3d11keyed::the_default_host_matches_windows) @test(sake::guests d3d11keyedbind::the_default_host_matches_windows)
pub struct ReleaseSync;

impl Operation for ReleaseSync {
    type Args = (ComObject, LargeInteger);
    type State<'a> = Locking<'a>;
    type Ask = Hold;
    type Next = Keyed;

    fn start(mut state: Locking<'_>, (this, key): Self::Args) -> Stepped<Keyed> {
        let (id, root) = keyed_resource(&state, this)?;
        let key = key.0;
        let Some(Ok(next)) = state.mutexes.get_mut(&root).map(|mutex| mutex.release(id, key)) else { return done(INVALID_CALL) };
        let wake = match next {
            Some(next) => Some(state.acquiring.get(&next).ok_or_else(|| missing("錠を渡すスレッドの合図が無い"))?.wake),
            None => None,
        };
        let released = unbind(&mut state, id)?;
        if released.is_empty() {
            return pass(wake);
        }
        Ok(Step::Ask(Hold::Drop(released), Keyed::Dropped { wake }))
    }

    fn resume(_: Locking<'_>, next: Keyed, _: Held) -> Stepped<Keyed> {
        match next {
            Keyed::Dropped { wake } => pass(wake),
            Keyed::Set => done(0),
            Keyed::Making { .. } | Keyed::Parked | Keyed::Waking { .. } => Err(missing("錠を返す続きに合わない知らせ")),
        }
    }
}
