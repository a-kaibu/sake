use kome::{Kernel, ObjectId, SignalMode, SignalSpec};
use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_winapi::args::AccessMask;

use super::*;
use crate::handles::Signal;
use crate::handles::rights::{Kind, Rights};
use crate::testing;

/// 本物の kome と、並びのメモリ。
struct World {
    kernel: Kernel,
    memory: BTreeMap<u32, u8>,
}

impl Memory for World {
    fn load(&mut self, process: ProcessId, at: Va, into: &mut [u8]) -> Result<(), Halt> {
        self.memory.load(process, at, into)
    }

    fn store(&mut self, process: ProcessId, at: Va, bytes: &[u8]) -> Result<(), Halt> {
        self.memory.store(process, at, bytes)
    }

    fn writable(&mut self, process: ProcessId, at: Va, len: usize) -> Result<(), Halt> {
        self.memory.writable(process, at, len)
    }
}

impl Signals for World {
    fn kernel(&mut self) -> &mut Kernel {
        &mut self.kernel
    }
}

/// 上限 `max` の合図を一つ持つ世界。
fn world(max: u64) -> (World, ProcessId, ObjectId) {
    let (mut kernel, process) = testing::process();
    let object = kernel.create_object(process, SignalSpec::new(SignalMode::Keep, max)).unwrap();
    (World { kernel, memory: (0x100..0x104).map(|at| (at, 0xEE)).collect() }, process, object)
}

/// `object` を指すハンドルの表。`asked` はハンドルに求めた権利。
fn table(semaphore: bool, object: ObjectId, asked: u32) -> (Handles, Handle) {
    let kind = if semaphore { Kind::Semaphore } else { Kind::Event };
    let signal = Signal { object, rights: Rights::created(kind, AccessMask(asked)) };
    let mut handles = Handles::default();
    let handle = handles.insert(if semaphore { Object::Semaphore(signal) } else { Object::Event(signal) }).unwrap();
    (handles, handle)
}

proptest! {
    /// 立てる・下ろす・起こすの後の合図の数は 1・0・0。権利の無いハンドルは何も変えない。
    #[test]
    fn events_follow_their_marks(marks in prop::collection::vec(0..3u8, 0..12), allowed in any::<bool>()) {
        let (mut world, process, object) = world(1);
        let (handles, handle) = table(false, object, if allowed { 0x001F_0003 } else { 0x0010_0000 });
        let mut set = 0;
        for mark in marks {
            let call = [set_event, reset_event, pulse_event][usize::from(mark)];
            let answer = call(Signaling { handles: &handles, world: &mut world, process }, (handle,)).unwrap();
            if allowed {
                set = u64::from(mark == 0);
                prop_assert_eq!(answer, Answer::new(1));
            } else {
                prop_assert_eq!(answer, Answer::fail(WinError::ACCESS_DENIED, 0));
            }
            prop_assert_eq!(world.kernel.signal_count(process, object), Ok(set));
        }
        let closed = Signaling { handles: &handles, world: &mut world, process };
        prop_assert_eq!(set_event(closed, (Handle(0x1000),)), Ok(Answer::fail(WinError::INVALID_HANDLE, 0)));
    }

    /// 数は上限まで足され、前の数を書く。超える分は何も変えない。
    #[test]
    fn releasing_a_semaphore_counts_up(releases in prop::collection::vec(-2..5i32, 0..12)) {
        let (mut world, process, object) = world(7);
        let (handles, handle) = table(true, object, 0x001F_0003);
        let mut count = 0u64;
        for add in releases {
            let state = Signaling { handles: &handles, world: &mut world, process };
            let answer = release_semaphore(state, (handle, Number(add.cast_unsigned()), Va::new(0x100))).unwrap();
            let next = u64::try_from(add).ok().filter(|add| *add > 0).map(|add| count.saturating_add(add));
            match next {
                None => prop_assert_eq!(answer, Answer::fail(WinError::INVALID_PARAMETER, 0)),
                Some(next) if next > 7 => prop_assert_eq!(answer, Answer::fail(WinError::TOO_MANY_POSTS, 0)),
                Some(next) => {
                    prop_assert_eq!(answer, Answer::new(1));
                    let written = Guest::new(&mut world.memory, process).read(Va::new(0x100)).map(u32::from_le_bytes);
                    prop_assert_eq!(written.ok(), u32::try_from(count).ok());
                    count = next;
                }
            }
            prop_assert_eq!(world.kernel.signal_count(process, object), Ok(count));
        }
    }
}
