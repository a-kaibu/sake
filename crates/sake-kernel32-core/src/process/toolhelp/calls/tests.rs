use super::*;
use crate::process::toolhelp::{Loaded, Running};
use crate::testing::{Bytes, process};
use kome::ProcessId;
use proptest::prelude::*;

/// 写しのハンドル。
const SNAPSHOT: u32 = 4;
/// 項目の番地。
const ENTRY: u32 = 0x3_0000;

pub(in crate::process::toolhelp) struct World {
    pub(in crate::process::toolhelp) memory: Bytes,
    process: ProcessId,
    pub(in crate::process::toolhelp) snapshots: Snapshots,
    key: SnapshotKey,
    /// 最後に作った写し。
    pub(in crate::process::toolhelp) latest: Option<SnapshotKey>,
}

impl World {
    pub(in crate::process::toolhelp) fn new(processes: Vec<Running>, modules: Vec<Loaded>) -> Self {
        let mut snapshots = Snapshots::default();
        let key = snapshots.take(processes, modules).unwrap();
        Self { memory: Bytes::default(), process: process().1, snapshots, key, latest: None }
    }

    fn sized(&mut self, size: u32) {
        self.memory.put(ENTRY, &size.to_le_bytes());
    }

    fn word(&mut self, offset: u32) -> Option<u32> {
        let at = Va::new(ENTRY).wrapping_add(offset);
        Guest::new(&mut self.memory, self.process).words::<1>(at).ok().map(|[word]| word)
    }
}

impl Walking for World {
    fn guest(&mut self) -> Guest<'_> {
        Guest::new(&mut self.memory, self.process)
    }

    fn held(&self, handle: Handle) -> Option<Object> {
        (handle.0 == SNAPSHOT).then_some(Object::Snapshot(self.key))
    }

    fn snapshots(&mut self) -> &mut Snapshots {
        &mut self.snapshots
    }

    fn code_page(&self) -> CodePage {
        CodePage::Western
    }

    fn pid(&self) -> u32 {
        77
    }
}

fn running(id: u32) -> Running {
    Running { id, threads: 1, parent: 0, priority: 8, name: b"a.exe".to_vec() }
}

fn loaded(base: u32) -> Loaded {
    Loaded { base, size: 0x1000, path: br"C:\d\a.exe".to_vec(), usage: 1 }
}

const ARGS: Args = (Handle(SNAPSHOT), Va::new(ENTRY));

type Function = fn(&mut dyn Walking, Args) -> Result<Answer, Halt>;

proptest! {
    /// 最初から順に読むと一覧の数だけ TRUE で、後は ERROR_NO_MORE_FILES。ANSI の Module32Next は th32ProcessID を書かない。
    #[test]
    fn walking_shows_each_entry_once(count in 1_u32..5, which in 0_usize..4) {
        let pairs: [(Function, Function, u32); 4] = [
            (process32_first, process32_next, PROCESS_LEN),
            (process32_first_wide, process32_next_wide, WIDE_PROCESS_LEN),
            (module32_first, module32_next, MODULE_LEN),
            (module32_first_wide, module32_next_wide, WIDE_MODULE_LEN),
        ];
        let (first, next, size) = pairs[which];
        let mut world = World::new((0..count).map(running).collect(), (0..count).map(loaded).collect());
        world.sized(size);
        prop_assert_eq!(first(&mut world, ARGS).unwrap().value, TRUE);
        let owner = world.word(12);
        for _ in 1..count {
            world.memory.put(ENTRY.wrapping_add(8), &0xDEAD_u32.to_le_bytes());
            prop_assert_eq!(next(&mut world, ARGS).unwrap().value, TRUE);
            if which == 2 {
                prop_assert_eq!(world.word(8), Some(0xDEAD));
                prop_assert_eq!(world.word(12), owner);
            }
        }
        let done = next(&mut world, ARGS).unwrap();
        prop_assert_eq!((done.value, done.error), (FALSE, Some(WinError::NO_MORE_FILES)));
    }

    /// 小さい dwSize と写しでないハンドルは書かずに断り、重なれば扱わない。
    #[test]
    fn short_entries_and_other_handles_are_refused(size in 0_u32..PROCESS_LEN, other in 8_u32..100) {
        let mut world = World::new(vec![running(1)], vec![loaded(0x10_0000)]);
        world.sized(size);
        let short: [(Function, WinError); 4] = [
            (process32_first, WinError::BAD_LENGTH),
            (process32_first_wide, WinError::BAD_LENGTH),
            (module32_first, WinError::INVALID_PARAMETER),
            (module32_first_wide, WinError::BAD_LENGTH),
        ];
        for (function, error) in short {
            prop_assert_eq!(function(&mut world, ARGS).unwrap().error, Some(error));
            prop_assert_eq!(world.word(4), None);
            prop_assert!(function(&mut world, (Handle(other), Va::new(ENTRY))).is_err());
        }
        world.sized(WIDE_MODULE_LEN);
        let others: [Function; 4] = [process32_next, process32_next_wide, module32_next, module32_next_wide];
        for function in others {
            prop_assert_eq!(function(&mut world, (Handle(other), Va::new(ENTRY))).unwrap().error, Some(WinError::INVALID_HANDLE));
        }
    }
}
