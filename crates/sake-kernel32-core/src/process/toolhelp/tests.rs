//! 一覧の写しと、その項目のバイトの性質。

use crate::process::toolhelp::Walk;
use crate::process::toolhelp::Closed;
use proptest::prelude::*;
use sake_winapi::alloc::{Blocks, SoleHeap};
use sake_winapi::guest::Va;

use super::{Loaded, NAME_LEN, Running, SnapshotKey, Snapshots, entry_bytes, file_name, numbers, terminated, wide_entry_bytes};

prop_compose! {
    fn running()(id in any::<u32>(), threads in any::<u32>(), parent in any::<u32>(), priority in any::<u32>(), name in proptest::collection::vec(1u8.., 0..300)) -> Running {
        Running { id, threads, parent, priority, name }
    }
}

prop_compose! {
    fn loaded()(base in any::<u32>(), size in any::<u32>(), usage in any::<u32>(), path in proptest::collection::vec(1u8.., 0..300)) -> Loaded {
        Loaded { base, size, path, usage }
    }
}

/// `bytes` の `at` 番目の 32 ビットの欄。
fn field(bytes: &[u8], at: usize) -> Option<u32> {
    let start = at.saturating_mul(4);
    bytes.get(start..start.saturating_add(4)).and_then(|four| <[u8; 4]>::try_from(four).ok()).map(u32::from_le_bytes)
}

proptest! {
    /// SizeOfImage は PE の見出しの位置の欄が指す見出しから読む。
    #[test]
    fn image_size_reads_the_header(at in (1_u32..0x20).prop_map(|word| word.wrapping_mul(4)), size in any::<u32>()) {
        let mut heap = SoleHeap::new();
        let base = heap.take(0x200, true).unwrap().unwrap();
        let mut guest = heap.guest();
        guest.write_words(Va::new(base.wrapping_add(0x3C)), &[at]).unwrap();
        guest.write_words(Va::new(base.wrapping_add(at).wrapping_add(0x50)), &[size]).unwrap();
        prop_assert_eq!(super::taking::image_size(&mut guest, Va::new(base)).unwrap(), size);
    }

    /// 二つの写しを混ぜて読んでも、各々は自分の一覧を始めから順に答え、終わりで止まり、最初からやり直せる。閉じた写しは答えない。
    #[test]
    fn snapshots_walk_their_own_lists(one in proptest::collection::vec(running(), 0..4), other in proptest::collection::vec(running(), 0..4), modules in proptest::collection::vec(loaded(), 0..4), steps in proptest::collection::vec((any::<bool>(), any::<bool>()), 0..24)) {
        let mut snapshots = Snapshots::default();
        let keys: Vec<SnapshotKey> = [snapshots.take(one.clone(), modules.clone()), snapshots.take(other.clone(), Vec::new())].into_iter().flatten().collect();
        prop_assert_eq!(keys.len(), 2);
        prop_assert_ne!(keys[0], keys[1]);
        let mut at = [0usize; 2];
        for (second, first) in steps {
            let which = usize::from(second);
            let list = if second { &other } else { &one };
            let here = if first { 0 } else { at[which] };
            prop_assert_eq!(snapshots.process(keys[which], if first { Walk::First } else { Walk::Next }), Ok(list.get(here).cloned()));
            at[which] = here.saturating_add(usize::from(here < list.len()));
        }
        for (at, module) in modules.iter().enumerate() {
            prop_assert_eq!(snapshots.module(keys[0], if at == 0 { Walk::First } else { Walk::Next }), Ok(Some(module.clone())));
        }
        prop_assert_eq!(snapshots.module(keys[0], if modules.is_empty() { Walk::First } else { Walk::Next }), Ok(None));
        prop_assert_eq!(snapshots.module(keys[1], Walk::First), Ok(None));
        snapshots.close(keys[0]);
        prop_assert_eq!(snapshots.process(keys[0], Walk::First), Err(Closed));
        prop_assert_eq!(snapshots.module(keys[0], Walk::First), Err(Closed));
        prop_assert_eq!(snapshots.process(keys[1], Walk::First), Ok(other.first().cloned()));
    }

    /// 項目のバイトは決まった位置に欄を持ち、名前は欄に収まる所までと終わりの 0。
    #[test]
    fn entries_hold_their_fields(process in running(), module in loaded(), owner in any::<u32>()) {
        let bytes = entry_bytes(&process);
        let units: Vec<u16> = process.name.iter().map(|byte| u16::from(*byte)).collect();
        let wide = wide_entry_bytes(&process, &units);
        for bytes in [&bytes, &wide] {
            prop_assert_eq!([1, 4, 5, 6].map(|at| field(bytes, at)), [process.id, process.threads, process.parent, process.priority].map(Some));
            prop_assert_eq!([0, 2, 3, 7].map(|at| field(bytes, at)), [Some(0); 4]);
        }
        let kept = process.name.len().min(NAME_LEN.saturating_sub(1));
        let named = terminated(&process.name, NAME_LEN);
        prop_assert_eq!(bytes.get(32..), Some(named.as_slice()));
        prop_assert_eq!(bytes.len(), kept.saturating_add(33));
        prop_assert_eq!(wide.len(), NAME_LEN.saturating_mul(2).saturating_add(32));
        let numbers = numbers(&module, owner);
        prop_assert_eq!([0, 1, 2, 3, 4, 5, 6].map(|at| field(&numbers, at)), [1, owner, module.usage, module.usage, module.base, module.size, module.base].map(Some));
        prop_assert!(module.path.ends_with(file_name(&module.path)));
    }
}
