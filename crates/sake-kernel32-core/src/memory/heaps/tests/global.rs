//! Global と Local の手の列についての性質。

use proptest::prelude::*;
use sake_mem::guest::{Va, host_len};
use sake_ordered::BTreeMap;
use sake_winapi::word::Word;

use super::World;
use crate::memory::globals::Globals;
use crate::memory::heaps::global::Blocks;
use crate::memory::moveable::{Asked, Family, MOVEABLE, ZEROINIT};

#[derive(Debug, Clone, Copy)]
enum Act {
    Alloc { moveable: bool, bytes: u32 },
    Resize { at: usize, bytes: u32 },
    Lock { at: usize },
    Unlock { at: usize },
    Free { at: usize },
}

fn acts() -> impl Strategy<Value = Act> {
    prop_oneof![
        3 => (any::<bool>(), 1_u32..3000).prop_map(|(moveable, bytes)| Act::Alloc { moveable, bytes }),
        3 => (0_usize..6, 1_u32..3000).prop_map(|(at, bytes)| Act::Resize { at, bytes }),
        2 => (0_usize..6).prop_map(|at| Act::Lock { at }),
        2 => (0_usize..6).prop_map(|at| Act::Unlock { at }),
        1 => (0_usize..6).prop_map(|at| Act::Free { at }),
    ]
}

/// 手ごとの、動かせるか、鍵の数、中身。
type Model = BTreeMap<u32, (bool, u32, Vec<u8>)>;

fn pattern(seed: u32, len: u32) -> Vec<u8> {
    (0..len).map(|at| seed.wrapping_add(at).to_le_bytes()[0] | 1).collect()
}

fn run(world: &mut World, globals: &mut Globals, model: &mut Model, act: Act) {
    let mut blocks = Blocks { globals, arena: world.arena(Word::Narrow) };
    let picked = |model: &Model, at: usize| model.iter().nth(at).map(|(&handle, entry)| (handle, entry.clone()));
    match act {
        Act::Alloc { moveable, bytes } => {
            let flags = if moveable { MOVEABLE | ZEROINIT } else { ZEROINIT };
            let handle = blocks.alloc(Family::Global, Asked { flags, bytes }).unwrap().value;
            assert_eq!(blocks.is_moveable(handle).unwrap(), moveable);
            let contents = blocks.contents(handle).unwrap();
            let bytes = pattern(handle, bytes);
            blocks.arena.guest().write(Va::new(contents.at), &bytes).unwrap();
            assert_eq!(model.insert(handle, (moveable, 0, bytes)), None);
        }
        Act::Resize { at, bytes } => {
            let Some((handle, (moveable, locks, mut old))) = picked(model, at) else { return };
            let answer = blocks.re_alloc(Family::Global, handle, Asked { flags: MOVEABLE | ZEROINIT, bytes }).unwrap();
            let now = answer.value;
            assert_ne!(now, 0);
            assert!(!moveable || now == handle);
            model.remove(&handle);
            old.resize(host_len(bytes), 0);
            model.insert(now, (moveable, locks, old));
        }
        Act::Lock { at } => {
            let Some((handle, (moveable, locks, bytes))) = picked(model, at) else { return };
            let pointer = blocks.lock(handle).unwrap().value;
            assert_eq!(pointer, blocks.contents(handle).unwrap().at);
            assert_eq!(blocks.handle_of(pointer).unwrap().value, handle);
            model.insert(handle, (moveable, if moveable { locks.saturating_add(1) } else { 0 }, bytes));
        }
        Act::Unlock { at } => {
            let Some((handle, (moveable, locks, bytes))) = picked(model, at) else { return };
            let answer = blocks.unlock(Family::Global, handle).unwrap();
            assert_eq!(answer.value != 0, !moveable || locks > 1);
            model.insert(handle, (moveable, locks.saturating_sub(1), bytes));
        }
        Act::Free { at } => {
            let Some((handle, _)) = picked(model, at) else { return };
            assert_eq!(blocks.free(handle).unwrap().value, 0);
            assert!(blocks.size(handle).is_err());
            model.remove(&handle);
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    /// どの順に確保・伸縮・鍵・解放をしても、手ごとの中身と大きさと鍵の数は模型と同じ。
    #[test]
    fn handles_keep_their_contents_and_locks(acts in proptest::collection::vec(acts(), 0..40)) {
        let (mut world, mut globals, mut model) = (World::default(), Globals::default(), Model::default());
        for act in acts {
            run(&mut world, &mut globals, &mut model, act);
            let mut blocks = Blocks { globals: &mut globals, arena: world.arena(Word::Narrow) };
            for (&handle, (moveable, locks, bytes)) in &model {
                prop_assert_eq!(host_len(blocks.size(handle).unwrap().value), bytes.len());
                let flags = blocks.flags(Family::Global, handle).unwrap().value;
                prop_assert_eq!(flags & 0xFF, if *moveable { *locks } else { 0 });
                let at = blocks.contents(handle).unwrap().at;
                let mut seen = vec![0; bytes.len()];
                blocks.arena.guest().read_into(Va::new(at), &mut seen).unwrap();
                prop_assert_eq!(&seen, bytes);
            }
        }
    }
}
