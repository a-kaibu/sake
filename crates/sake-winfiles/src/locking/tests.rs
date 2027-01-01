//! 錠の試験: 外れた錠は並んだ順に、掛けられるものの全てへ渡り、終わったスレッドは列に残らない。掛けた範囲は同じ範囲でだけ外れる。

use kome::{ObjectId, ThreadId};
use proptest::prelude::*;
use sake_host::{FileToken, HostPath};
use sake_kernel32_core::error::WinError;
use sake_kernel32_core::handles::{FileKey, Object};
use sake_kernel32_core::notice::Sheet;
use sake_kernel32_core::sync::EndKey;
use sake_kernel32_core::word::{FALSE, TRUE};
use sake_ordered::BTreeMap;
use sake_winapi::args::{DataLength, Handle, Number, Reserved};
use sake_winapi::guest::Va;
use sake_winapi::portable::{OverlappedAt, Portable};
use sake_winapi::step::{Answer, Halt};
use sake_winapi::word::Word;

use super::{LockWaits, Locking, Waiting, freed, lock_file, unlock_file, unlock_file_ex};
use crate::files::{Access, Files, Hold, Opening, Share, Span};

const ONE: u32 = 4;
const TWO: u32 = 8;

fn opened(files: &mut Files, token: u64) -> FileKey {
    let opening = Opening { access: Access { read: true, ..Access::WRITE }, share: Share::ALL, vanishes: false };
    files.insert(FileToken(token), HostPath::new(Vec::new()).folded(), opening, 0)
}

/// 二つのハンドルが同じファイルを開いた世界。
pub(crate) struct World {
    pub(crate) files: Files,
    pub(crate) keys: [FileKey; 2],
    waits: LockWaits,
    woken: Vec<ThreadId>,
    done: Vec<FileKey>,
    pub(crate) memory: BTreeMap<u32, u8>,
    /// ハンドルを閉じる試験の覚え。
    pub(crate) handles: sake_kernel32_core::handles::Handles,
    pub(crate) closed: Vec<FileKey>,
    pub(crate) released: Vec<Object>,
}

impl World {
    pub(crate) fn new() -> Self {
        let mut files = Files::default();
        let keys = [opened(&mut files, 1), opened(&mut files, 1)];
        World { files, keys, waits: LockWaits::default(), woken: Vec::new(), done: Vec::new(), memory: BTreeMap::new(), handles: sake_kernel32_core::handles::Handles::default(), closed: Vec::new(), released: Vec::new() }
    }
}

impl Sheet for World {
    fn width(&self) -> Word {
        Word::Narrow
    }

    fn object(&self, handle: u32) -> Option<Object> {
        let at = match handle {
            ONE => 0,
            TWO => 1,
            _ => return None,
        };
        self.keys.get(at).copied().map(Object::File)
    }

    fn read(&mut self, at: Va, into: &mut [u8]) -> Result<(), Halt> {
        crate::testing::load(&self.memory, at, into);
        Ok(())
    }

    fn write(&mut self, at: Va, bytes: &[u8]) -> Result<(), Halt> {
        crate::testing::store(&mut self.memory, at, bytes);
        Ok(())
    }

    fn signal(&mut self, _: ObjectId, _: u64) -> Result<(), Halt> {
        Ok(())
    }

    fn retain(&mut self, _: ObjectId) -> Result<(), Halt> {
        Ok(())
    }

    fn release(&mut self, _: ObjectId) -> Result<(), Halt> {
        Ok(())
    }
}

impl Locking for World {
    fn files(&mut self) -> &mut Files {
        &mut self.files
    }

    fn lock_waits(&mut self) -> &mut LockWaits {
        &mut self.waits
    }

    fn pipe_busy(&self, _: EndKey) -> bool {
        false
    }

    fn overlapped_file(&self, _: FileKey) -> bool {
        false
    }

    fn locker(&self) -> ThreadId {
        thread(0)
    }

    fn lock_signal(&mut self) -> Result<ObjectId, Halt> {
        Err(Halt::Exhausted(kome::Resource::Objects))
    }

    fn wake(&mut self, thread: ThreadId) -> Result<(), Halt> {
        self.woken.push(thread);
        Ok(())
    }

    fn request_done(&mut self, key: FileKey) {
        self.done.push(key);
    }
}

fn thread(at: usize) -> ThreadId {
    sake_testkit::some_threads::<4>().unwrap()[at]
}

fn span(start: u64, len: u64) -> Span {
    Span::within(sake_geom::Span { start, len })
}

fn line(waiting: &[(ThreadId, FileKey, u64, Hold)]) -> LockWaits {
    let mut waits = LockWaits::default();
    for &(thread, key, start, hold) in waiting {
        waits.line_up(Waiting { thread, key, span: span(start, 4), hold }, None);
    }
    waits
}

fn granted(waits: &mut LockWaits, files: &mut Files) -> Vec<ThreadId> {
    waits.grant(files).into_iter().map(|waiting| waiting.thread).collect()
}

#[test]
fn freed_locks_go_to_the_waiting_in_line() {
    let [a, b, c, d] = sake_testkit::some_threads().unwrap();
    let mut files = Files::default();
    let (one, two) = (opened(&mut files, 1), opened(&mut files, 1));
    assert!(files.lock(one, span(0, 8), Hold::Exclusive));
    let mut waits = line(&[(a, two, 0, Hold::Shared), (b, two, 0, Hold::Exclusive), (c, two, 2, Hold::Shared), (d, two, 4, Hold::Exclusive)]);
    assert_eq!(granted(&mut waits, &mut files), []);
    assert!(files.unlock(one, span(0, 8)));
    // 排他の b は先に掛かった共有の a とぶつかって待ち続け、後ろの c と d は追い越す。
    assert_eq!(granted(&mut waits, &mut files), [a, c]);
    assert!(files.unlock(two, span(2, 4)));
    assert_eq!(granted(&mut waits, &mut files), [d]);
    assert!(files.unlock(two, span(0, 4)));
    assert_eq!(granted(&mut waits, &mut files), [b]);
}

#[test]
fn an_ended_thread_leaves_the_lock_line() {
    let [a, b] = sake_testkit::some_threads().unwrap();
    let key = opened(&mut Files::default(), 1);
    let mut waits = line(&[(a, key, 0, Hold::Shared)]);
    assert!(waits.waits_on(key));
    assert_eq!(waits.forget(b).key, None);
    assert_eq!(waits.forget(a).key, Some(key));
    assert_eq!(waits.forget(a).key, None);
    assert!(!waits.waits_on(key));
}

fn range(handle: u32, start: u32, len: u32) -> super::RangeArgs {
    (Handle(handle), Number(start), Number(0), DataLength(len), DataLength(0))
}

proptest! {
    #[test]
    fn grant_takes_every_free_range_in_line(starts in proptest::collection::vec(0u64..20, 1..4)) {
        let threads = sake_testkit::some_threads::<4>().unwrap();
        let mut files = Files::default();
        let key = opened(&mut files, 1);
        let mut waits = LockWaits::default();
        for (&thread, &start) in threads.iter().zip(&starts) {
            waits.line_up(Waiting { thread, key, span: span(start, 4), hold: Hold::Exclusive }, None);
        }
        let mut taken: Vec<u64> = Vec::new();
        let mut expected = Vec::new();
        for (&thread, &start) in threads.iter().zip(&starts) {
            if taken.iter().all(|&other| other.abs_diff(start) >= 4) {
                taken.push(start);
                expected.push(thread);
            }
        }
        prop_assert_eq!(granted(&mut waits, &mut files), expected);
        prop_assert_eq!(waits.waits_on(key), taken.len() < starts.len());
    }

    #[test]
    fn a_lock_is_taken_and_released_by_its_range(start in 0u32..1000, len in 1u32..1000, shift in 0u32..2000) {
        let mut world = World::new();
        prop_assert_eq!(lock_file(&mut world, range(ONE, start, len)), Ok(Answer::new(TRUE)));
        let overlaps = shift < start.wrapping_add(len) && start < shift.wrapping_add(len);
        let next = start.wrapping_add(1);
        let second = lock_file(&mut world, range(TWO, shift, len));
        let expected = if overlaps { Answer::fail(WinError::LOCK_VIOLATION, FALSE) } else { Answer::new(TRUE) };
        prop_assert_eq!(second, Ok(expected));
        prop_assert_eq!(unlock_file(&mut world, range(ONE, next, len)).map(|answer| answer == Answer::new(TRUE)), Ok(!overlaps && shift == next));
        prop_assert_eq!(unlock_file(&mut world, range(ONE, start, len)), Ok(Answer::new(TRUE)));
        prop_assert_eq!(unlock_file(&mut world, range(ONE, start, len)), Ok(Answer::fail(WinError::NOT_LOCKED, FALSE)));
    }

    #[test]
    fn unlocking_wakes_the_waiting(len in 1u64..100, reserved in 0u32..3) {
        let mut world = World::new();
        let [one, two] = world.keys;
        prop_assert!(world.files.lock(one, span(0, len), Hold::Exclusive));
        world.files.begin(two);
        world.waits.line_up(Waiting { thread: thread(1), key: two, span: span(0, len), hold: Hold::Shared }, None);
        prop_assert_eq!(freed(&mut world), Ok(()));
        prop_assert!(world.woken.is_empty());
        let low = u32::try_from(len).unwrap();
        let at = <OverlappedAt as Portable>::from_slot(0x1000, Word::Narrow).unwrap();
        let answer = unlock_file_ex(&mut world, (Handle(ONE), Reserved(reserved), DataLength(low), DataLength(0), at));
        if reserved == 0 {
            prop_assert_eq!(answer.map(|answer| answer == Answer::new(TRUE)), Ok(true));
            prop_assert_eq!(&world.woken, &vec![thread(1)]);
            prop_assert_eq!(&world.done, &vec![two]);
        } else {
            prop_assert_eq!(answer, Ok(Answer::fail(WinError::INVALID_PARAMETER, FALSE)));
            prop_assert!(world.woken.is_empty());
        }
    }
}
