//! 待つ関数の規則の模型: 合図の数と、mutex の持ち主を、呼び出しごとに一つずつ進める。

use sake_winapi::error::WinError;

/// 一つのハンドルの指すもの。番地のように並べ、ハンドルは位置に 1 を足した数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Thing {
    /// mutex。持ち主と持った数、捨てられた印。
    Mutex { owner: Option<u32>, depth: u32, abandoned: bool },
    /// 自動リセットのイベント。
    Event { set: bool },
    /// 上限が 2 のセマフォ。
    Semaphore { count: u32 },
    /// 待てない写像。
    Section,
    /// 開いていない。
    Missing,
}

/// 答え: 値と最後のエラー。
pub type Said = (u32, Option<WinError>);

const FAILED: u32 = 0xFFFF_FFFF;
const ALERTED: u32 = 0xC0;
const TIMED_OUT: u32 = 258;

/// 呼び方。
#[derive(Clone, Copy, Debug)]
pub struct Caller {
    /// スレッドの番号。
    pub me: u32,
    /// 警告可能で、積まれた手続きがあるか。
    pub alerted: bool,
}

const fn fail(error: WinError) -> Said {
    (FAILED, Some(error))
}

impl Thing {
    /// `me` が待たずに取れるか。
    pub const fn ready(self, me: u32) -> bool {
        match self {
            Self::Mutex { owner: Some(owner), .. } => owner == me,
            Self::Mutex { owner: None, .. } => true,
            Self::Event { set } => set,
            Self::Semaphore { count } => count > 0,
            Self::Section | Self::Missing => false,
        }
    }

    /// kome の合図の数。
    pub fn signals(self) -> Option<u64> {
        match self {
            Self::Mutex { owner, .. } => Some(u64::from(owner.is_none())),
            Self::Event { set } => Some(u64::from(set)),
            Self::Semaphore { count } => Some(u64::from(count)),
            Self::Section | Self::Missing => None,
        }
    }

    const fn unwaitable(self) -> Option<WinError> {
        match self {
            Self::Mutex { .. } | Self::Event { .. } | Self::Semaphore { .. } => None,
            Self::Section => Some(WinError::ACCESS_DENIED),
            Self::Missing => Some(WinError::INVALID_HANDLE),
        }
    }

    /// `me` が取った後と、捨てられた mutex だったか。
    const fn taken(self, me: u32) -> (Self, bool) {
        match self {
            Self::Mutex { depth, abandoned, .. } => (Self::Mutex { owner: Some(me), depth: depth.saturating_add(1), abandoned: false }, abandoned),
            Self::Event { .. } => (Self::Event { set: false }, false),
            Self::Semaphore { count } => (Self::Semaphore { count: count.saturating_sub(1) }, false),
            Self::Section | Self::Missing => (self, false),
        }
    }

    /// `me` が合図した後。
    fn signaled(self, me: u32) -> Result<Self, WinError> {
        match self {
            Self::Mutex { owner, depth, abandoned } if owner == Some(me) => {
                let depth = depth.saturating_sub(1);
                Ok(Self::Mutex { owner: owner.filter(|_| depth > 0), depth, abandoned })
            }
            Self::Mutex { .. } => Err(WinError::NOT_OWNER),
            Self::Event { .. } => Ok(Self::Event { set: true }),
            Self::Semaphore { count: 2 } => Err(WinError::TOO_MANY_POSTS),
            Self::Semaphore { count } => Ok(Self::Semaphore { count: count.saturating_add(1) }),
            Self::Section | Self::Missing => Err(WinError::INVALID_HANDLE),
        }
    }
}

/// ハンドル `handle` の位置。
fn place(handle: u32) -> Option<usize> {
    usize::try_from(handle).ok()?.checked_sub(1)
}

/// ハンドル `handle` の指すもの。
fn thing(things: &[Thing], handle: u32) -> Thing {
    place(handle).and_then(|place| things.get(place)).copied().unwrap_or(Thing::Missing)
}

/// ハンドル `handle` の指すものを取る。捨てられた mutex なら `true`。
fn take(things: &mut [Thing], handle: u32, me: u32) -> bool {
    let (next, abandoned) = thing(things, handle).taken(me);
    put(things, handle, next);
    abandoned
}

fn put(things: &mut [Thing], handle: u32, next: Thing) {
    if let Some(slot) = place(handle).and_then(|place| things.get_mut(place)) {
        *slot = next;
    }
}

/// 一つを待つ。`handle` が `None` なら自分のプロセス。
pub fn single(things: &mut [Thing], handle: Option<u32>, Caller { me, alerted }: Caller) -> Said {
    if let Some(error) = handle.and_then(|handle| thing(things, handle).unwaitable()) {
        return fail(error);
    }
    match handle {
        _ if alerted => (ALERTED, None),
        Some(handle) if thing(things, handle).ready(me) => (if take(things, handle, me) { 0x80 } else { 0 }, None),
        Some(_) | None => (TIMED_OUT, None),
    }
}

/// mutex を一度放す。
pub fn release(things: &mut [Thing], handle: u32, me: u32) -> Said {
    match thing(things, handle) {
        mutex @ Thing::Mutex { .. } => match mutex.signaled(me) {
            Ok(next) => {
                put(things, handle, next);
                (1, None)
            }
            Err(error) => (0, Some(error)),
        },
        Thing::Event { .. } | Thing::Semaphore { .. } | Thing::Section | Thing::Missing => (0, Some(WinError::INVALID_HANDLE)),
    }
}

/// `signal` を合図してから `handle` を待つ。
pub fn signal_and_wait(things: &mut [Thing], signal: Option<u32>, handle: Option<u32>, caller: Caller) -> Said {
    let signaled = match signal.map(|signal| thing(things, signal)) {
        Some(Thing::Missing) => return fail(WinError::INVALID_HANDLE),
        Some(thing) => thing.signaled(caller.me),
        None => Err(WinError::INVALID_HANDLE),
    };
    if let Some(error) = handle.and_then(|handle| thing(things, handle).unwaitable()) {
        return fail(error);
    }
    match signaled {
        Ok(next) => {
            if let Some(signal) = signal {
                put(things, signal, next);
            }
            single(things, handle, caller)
        }
        Err(error) => fail(error),
    }
}

/// 複数を待つ。
pub fn several(things: &mut [Thing], handles: &[u32], all: bool, Caller { me, alerted }: Caller) -> Said {
    if handles.is_empty() || handles.len() > 64 {
        return fail(WinError::INVALID_PARAMETER);
    }
    if let Some(error) = handles.iter().find_map(|handle| thing(things, *handle).unwaitable()) {
        return fail(error);
    }
    if all && (1..=7u32).any(|one| handles.iter().filter(|handle| **handle == one).count() > 1) {
        return fail(WinError::INVALID_PARAMETER);
    }
    if alerted {
        return (ALERTED, None);
    }
    if all {
        if !handles.iter().all(|handle| thing(things, *handle).ready(me)) {
            return (TIMED_OUT, None);
        }
        let abandoned = handles.iter().filter(|handle| take(things, **handle, me)).count();
        return (if abandoned > 0 { 0x80 } else { 0 }, None);
    }
    let Some((index, handle)) = (0u32..).zip(handles).find(|(_, handle)| thing(things, **handle).ready(me)) else { return (TIMED_OUT, None) };
    let base = if take(things, *handle, me) { 0x80u32 } else { 0 };
    (base.saturating_add(index), None)
}

/// スレッド `me` が終わる。
pub fn exit(things: &mut [Thing], me: u32) {
    for thing in things {
        if let Thing::Mutex { owner, .. } = thing
            && *owner == Some(me)
        {
            *thing = Thing::Mutex { owner: None, depth: 0, abandoned: true };
        }
    }
}
