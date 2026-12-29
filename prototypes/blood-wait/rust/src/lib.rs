//! syncw の Blood 版と一対一の Rust 版 (比較用)。

pub mod bench;
pub mod model;

pub const WAIT_OBJECT_0: u32 = 0;
pub const WAIT_ABANDONED: u32 = 0x80;
pub const WAIT_IO_COMPLETION: u32 = 0xC0;
pub const WAIT_TIMEOUT: u32 = 0x102;
pub const WAIT_FAILED: u32 = 0xFFFF_FFFF;
pub const MOST_TARGETS: usize = 64;
pub const CURRENT_PROCESS: u32 = 0xFFFF_FFFF;
pub const CURRENT_THREAD: u32 = 0xFFFF_FFFE;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused {
    AccessDenied,
    InvalidHandle,
    InvalidParameter,
    NotOwner,
    TooManyPosts,
}

impl Refused {
    #[must_use]
    pub const fn code(self) -> u32 {
        match self {
            Refused::AccessDenied => 5,
            Refused::InvalidHandle => 6,
            Refused::InvalidParameter => 87,
            Refused::NotOwner => 288,
            Refused::TooManyPosts => 298,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RecursionOverflow;

/// 断りか、重ね持ちの溢れ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Failed {
    Refused(Refused),
    Overflow(RecursionOverflow),
}

impl From<Refused> for Failed {
    fn from(r: Refused) -> Failed {
        Failed::Refused(r)
    }
}

impl From<RecursionOverflow> for Failed {
    fn from(o: RecursionOverflow) -> Failed {
        Failed::Overflow(o)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Owner {
    Free { abandoned: bool },
    Held { thread: u32, depth: std::num::NonZeroU32 },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Object {
    Event { manual: bool, set: bool },
    Semaphore { count: u32, most: u32 },
    Mutex { owner: Owner },
    Thread { exited: bool },
    Section,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Slot {
    pub object: usize,
    pub waits: bool,
    pub changes: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct World {
    pub objects: Vec<Object>,
    pub slots: Vec<Option<Slot>>,
    pub queued: Vec<u32>,
}

impl Object {
    #[must_use]
    pub fn ready(self, me: u32) -> bool {
        match self {
            Object::Event { set, .. } => set,
            Object::Semaphore { count, .. } => count > 0,
            Object::Mutex { owner: Owner::Free { .. } } => true,
            Object::Mutex { owner: Owner::Held { thread, .. } } => thread == me,
            Object::Thread { exited } => exited,
            Object::Section => false,
        }
    }

    /// `me` が取った後と、捨てられた mutex だったか。
    #[must_use]
    pub fn taken(self, me: u32) -> Option<(Object, bool)> {
        use std::num::NonZeroU32;
        Some(match self {
            Object::Event { manual, set } => (Object::Event { manual, set: set && manual }, false),
            Object::Semaphore { count, most } => (Object::Semaphore { count: count - 1, most }, false),
            Object::Mutex { owner: Owner::Free { abandoned } } => (Object::Mutex { owner: Owner::Held { thread: me, depth: NonZeroU32::MIN } }, abandoned),
            Object::Mutex { owner: Owner::Held { depth, .. } } => (Object::Mutex { owner: Owner::Held { thread: me, depth: depth.checked_add(1)? } }, false),
            Object::Thread { .. } => (self, false),
            Object::Section => return None,
        })
    }
}

impl Owner {
    pub fn released(self, me: u32) -> Result<Owner, Refused> {
        match self {
            Owner::Held { thread, depth } if thread == me => Ok(match std::num::NonZeroU32::new(depth.get() - 1) {
                Some(depth) => Owner::Held { thread, depth },
                None => Owner::Free { abandoned: false },
            }),
            _ => Err(Refused::NotOwner),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Mode {
    Any,
    All,
}

/// 待つ対象の並び。二つまではヒープを使わずに持つ。
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Targets {
    Few { len: u8, at: [Option<usize>; 2] },
    Many(Vec<Option<usize>>),
}

impl Targets {
    #[must_use]
    pub fn as_slice(&self) -> &[Option<usize>] {
        match self {
            Targets::Few { len, at } => &at[..usize::from(*len)],
            Targets::Many(all) => all,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Pending {
    pub me: u32,
    pub targets: Targets,
    pub mode: Mode,
    pub alertable: bool,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Step {
    Done(u32),
    Blocked(Pending),
}

impl World {
    pub fn open(&mut self, object: Object) -> u32 {
        self.objects.push(object);
        self.alias(Slot { object: self.objects.len() - 1, waits: true, changes: true })
    }

    pub fn alias(&mut self, slot: Slot) -> u32 {
        self.slots.push(Some(slot));
        u32::try_from(self.slots.len()).expect("ハンドルの数") * 4
    }

    pub fn event(&mut self, manual: bool, set: bool) -> u32 {
        self.open(Object::Event { manual, set })
    }

    pub fn semaphore(&mut self, first: i32, most: i32) -> Result<u32, Refused> {
        if most <= 0 || first < 0 || first > most {
            return Err(Refused::InvalidParameter);
        }
        Ok(self.open(Object::Semaphore { count: first.cast_unsigned(), most: most.cast_unsigned() }))
    }

    pub fn mutex(&mut self, owner: Option<u32>) -> u32 {
        let owner = owner.map_or(Owner::Free { abandoned: false }, |thread| Owner::Held { thread, depth: std::num::NonZeroU32::MIN });
        self.open(Object::Mutex { owner })
    }

    pub fn thread(&mut self) -> u32 {
        self.open(Object::Thread { exited: false })
    }

    pub fn section(&mut self) -> u32 {
        self.open(Object::Section)
    }

    #[must_use]
    pub fn slot(&self, handle: u32) -> Option<Slot> {
        if handle == 0 || handle % 4 != 0 {
            return None;
        }
        *self.slots.get(usize::try_from(handle / 4 - 1).ok()?)?
    }

    #[must_use]
    pub fn object(&self, handle: u32) -> Option<Object> {
        Some(self.objects[self.slot(handle)?.object])
    }

    pub fn close(&mut self, handle: u32) -> Result<(), Refused> {
        self.slot(handle).ok_or(Refused::InvalidHandle)?;
        self.slots[(handle / 4 - 1) as usize] = None;
        Ok(())
    }

    pub fn set_event(&mut self, handle: u32, set: bool) -> Result<(), Refused> {
        let slot = self.slot(handle).ok_or(Refused::InvalidHandle)?;
        let Object::Event { manual, .. } = self.objects[slot.object] else { return Err(Refused::InvalidHandle) };
        if !slot.changes {
            return Err(Refused::AccessDenied);
        }
        self.objects[slot.object] = Object::Event { manual, set };
        Ok(())
    }

    pub fn release_semaphore(&mut self, handle: u32, add: i32) -> Result<u32, Refused> {
        if add <= 0 {
            return Err(Refused::InvalidParameter);
        }
        let slot = self.slot(handle).ok_or(Refused::InvalidHandle)?;
        let Object::Semaphore { count, most } = self.objects[slot.object] else { return Err(Refused::InvalidHandle) };
        if !slot.changes {
            return Err(Refused::AccessDenied);
        }
        let more = add.cast_unsigned();
        if more > most - count {
            return Err(Refused::TooManyPosts);
        }
        self.objects[slot.object] = Object::Semaphore { count: count + more, most };
        Ok(count)
    }

    pub fn release_mutex(&mut self, handle: u32, me: u32) -> Result<(), Refused> {
        let slot = self.slot(handle).ok_or(Refused::InvalidHandle)?;
        let Object::Mutex { owner } = self.objects[slot.object] else { return Err(Refused::InvalidHandle) };
        self.objects[slot.object] = Object::Mutex { owner: owner.released(me)? };
        Ok(())
    }

    pub fn exit(&mut self, me: u32, handle: Option<u32>) {
        for object in &mut self.objects {
            if matches!(object, Object::Mutex { owner: Owner::Held { thread, .. } } if *thread == me) {
                *object = Object::Mutex { owner: Owner::Free { abandoned: true } };
            }
        }
        if let Some(slot) = handle.and_then(|h| self.slot(h)) {
            self.objects[slot.object] = Object::Thread { exited: true };
        }
    }

    fn take(&mut self, object: usize, me: u32) -> Result<bool, RecursionOverflow> {
        let (after, abandoned) = self.objects[object].taken(me).ok_or(RecursionOverflow)?;
        self.objects[object] = after;
        Ok(abandoned)
    }

    pub fn attempt(&mut self, p: &Pending) -> Result<Option<u32>, RecursionOverflow> {
        if p.alertable && self.queued.contains(&p.me) {
            self.queued.retain(|&q| q != p.me);
            return Ok(Some(WAIT_IO_COMPLETION));
        }
        let ready = |world: &World, t: Option<usize>| t.is_some_and(|t| world.objects[t].ready(p.me));
        match p.mode {
            Mode::Any => {
                for (i, &t) in p.targets.as_slice().iter().enumerate() {
                    if let Some(t) = t
                        && ready(self, Some(t))
                    {
                        let base = if self.take(t, p.me)? { WAIT_ABANDONED } else { WAIT_OBJECT_0 };
                        return Ok(Some(i as u32 + base));
                    }
                }
                Ok(None)
            }
            Mode::All => {
                if p.targets.as_slice().is_empty() || !p.targets.as_slice().iter().all(|&t| ready(self, t)) {
                    return Ok(None);
                }
                let mut value = WAIT_OBJECT_0;
                for &t in p.targets.as_slice().iter().flatten() {
                    if self.take(t, p.me)? {
                        value = WAIT_ABANDONED;
                    }
                }
                Ok(Some(value))
            }
        }
    }

    pub fn expire(&mut self, p: &Pending) -> Result<u32, RecursionOverflow> {
        Ok(self.attempt(p)?.unwrap_or(WAIT_TIMEOUT))
    }

    fn settle(&mut self, p: Pending, millis: u32) -> Result<Step, RecursionOverflow> {
        if let Some(value) = self.attempt(&p)? {
            return Ok(Step::Done(value));
        }
        Ok(if millis == 0 { Step::Done(WAIT_TIMEOUT) } else { Step::Blocked(p) })
    }

    fn aim(&self, handle: u32) -> Result<Option<usize>, Refused> {
        if handle == CURRENT_PROCESS || handle == CURRENT_THREAD {
            return Ok(None);
        }
        let slot = self.slot(handle).ok_or(Refused::InvalidHandle)?;
        if self.objects[slot.object] == Object::Section || !slot.waits {
            return Err(Refused::AccessDenied);
        }
        Ok(Some(slot.object))
    }

    pub fn wait_one(&mut self, me: u32, handle: u32, millis: u32, alertable: bool) -> Result<Step, Failed> {
        let targets = Targets::Few { len: 1, at: [self.aim(handle)?, None] };
        Ok(self.settle(Pending { me, targets, mode: Mode::Any, alertable }, millis)?)
    }

    pub fn wait_many(&mut self, me: u32, handles: &[u32], all: bool, millis: u32, alertable: bool) -> Result<Step, Failed> {
        if handles.is_empty() || handles.len() > MOST_TARGETS {
            return Err(Refused::InvalidParameter.into());
        }
        let targets = match *handles {
            [a] => Targets::Few { len: 1, at: [self.aim(a)?, None] },
            [a, b] => Targets::Few { len: 2, at: [self.aim(a)?, self.aim(b)?] },
            _ => Targets::Many(handles.iter().map(|&h| self.aim(h)).collect::<Result<Vec<_>, _>>()?),
        };
        let list = targets.as_slice();
        if all && list.iter().enumerate().any(|(i, t)| list[..i].contains(t)) {
            return Err(Refused::InvalidParameter.into());
        }
        let mode = if all { Mode::All } else { Mode::Any };
        Ok(self.settle(Pending { me, targets, mode, alertable }, millis)?)
    }

    pub fn signal_and_wait(&mut self, me: u32, signal: u32, handle: u32, millis: u32, alertable: bool) -> Result<Step, Failed> {
        let pseudo = signal == CURRENT_PROCESS || signal == CURRENT_THREAD;
        if !pseudo && self.slot(signal).is_none() {
            return Err(Refused::InvalidHandle.into());
        }
        self.aim(handle)?;
        let slot = self.slot(signal).ok_or(Refused::InvalidHandle)?;
        match self.objects[slot.object] {
            Object::Event { .. } => self.set_event(signal, true)?,
            Object::Semaphore { .. } => {
                self.release_semaphore(signal, 1)?;
            }
            Object::Mutex { .. } => self.release_mutex(signal, me)?,
            Object::Thread { .. } | Object::Section => return Err(Refused::InvalidHandle.into()),
        }
        self.wait_one(me, handle, millis, alertable)
    }
}
