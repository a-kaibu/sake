use crate::process::toolhelp::Walk;
use proptest::prelude::*;

use super::*;
use crate::process::toolhelp::calls::tests::World;
use crate::process::toolhelp::{INHERIT, SNAP_MODULE, SNAP_PROCESS};

/// 他の動いているプロセス。
const OTHER: u32 = 80;
/// 実行ファイルの基底。
const BASE: u32 = 0x40_0000;
/// 新しいハンドル。
const MADE: u32 = 0x20;

impl Taking for World {
    fn members(&self) -> Vec<Member<'_>> {
        [self.pid(), OTHER].map(|pid| Member { pid, parent: 1, threads: 2, priority: 8, name: "a.exe" }).to_vec()
    }

    fn bases(&mut self) -> Result<Vec<u32>, Halt> {
        Ok(vec![BASE])
    }

    fn module(&self, _: u32) -> Option<(&[u8], u32)> {
        Some((b"C:\\a.exe", 3))
    }

    fn insert(&mut self, object: Object) -> Option<Handle> {
        if let Object::Snapshot(key) = object {
            self.latest = Some(key);
        }
        Some(Handle(MADE))
    }
}

proptest! {
    /// 写しは求めた一覧だけを持ち、プロセスは番号の順、モジュールは見出しの大きさを持つ。他のプロセスのモジュールは扱わず、動いていない番号は断る。
    #[test]
    fn a_snapshot_holds_what_was_asked(lists in 1_u32..4, inherit in any::<bool>(), size in any::<u32>(), number in prop_oneof![Just(0_u32), Just(77), Just(OTHER), 100_u32..200]) {
        let mut world = World::new(Vec::new(), Vec::new());
        world.memory.put(BASE.saturating_add(PE_AT), &0x80_u32.to_le_bytes());
        world.memory.put(BASE.saturating_add(0x80).saturating_add(IMAGE_SIZE_AT), &size.to_le_bytes());
        let (processes, modules) = (lists & 1 != 0, lists & 2 != 0);
        let flags = [(processes, SNAP_PROCESS), (modules, SNAP_MODULE), (inherit, INHERIT)].into_iter().filter(|(asked, _)| *asked).fold(0, |flags, (_, flag)| flags | flag);
        let answer = create_snapshot(&mut world, (Flags(flags), ProcessNumber(number)));
        if modules && number == OTHER {
            prop_assert!(matches!(answer, Err(Halt::Refused(_))));
            return Ok(());
        }
        if modules && number >= 100 {
            prop_assert_eq!(answer, Ok(Answer::fail(WinError::INVALID_PARAMETER, FAILED)));
            return Ok(());
        }
        prop_assert_eq!(answer, Ok(Answer::new(MADE)));
        // 模型の写しの次の鍵が、作った写し。
        let key = world.latest.ok_or(TestCaseError::fail("写しが無い"))?;
        let mut ids = Vec::new();
        while let Ok(Some(process)) = world.snapshots.process(key, if ids.is_empty() { Walk::First } else { Walk::Next }) {
            ids.push(process.id);
        }
        prop_assert_eq!(ids, if processes { vec![0, SYSTEM_PROCESS, REGISTRY_PROCESS, 77, OTHER] } else { Vec::new() });
        let module = world.snapshots.module(key, Walk::First).unwrap();
        prop_assert_eq!(module.map(|module| (module.base, module.size, module.usage)), modules.then_some((BASE, size, 3)));
    }
}
