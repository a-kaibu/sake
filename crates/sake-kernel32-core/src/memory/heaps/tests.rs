//! ヒープの操作の列についての性質。使っているブロックは重ならず、中身は解放するまで残る。

mod entry;
mod global;
mod global_entry;
mod information;
mod machine;

use proptest::prelude::*;
use sake_mem::guest::{Va, host_len};
use sake_ordered::BTreeMap;
use sake_winapi::word::{FALSE, TRUE, Word};

use self::machine::Machine;
use super::arena::Resizing;
use super::calls::{Created, Reallocated};
use super::{Arena, HEAP_NO_SERIALIZE, HEAP_ZERO_MEMORY, Heaps, PROCESS_HEAP, Target, Which, align};
use crate::memory::space::Space;

#[derive(Default)]
struct World {
    heaps: Heaps,
    space: Space,
    machine: Machine,
    id: Option<kome::ProcessId>,
}

impl World {
    fn arena(&mut self, word: Word) -> Arena<'_> {
        Arena { heaps: &mut self.heaps, space: &mut self.space, process: &mut self.machine, id: *self.id.get_or_insert_with(|| crate::testing::process().1), word }
    }
}

#[derive(Debug, Clone, Copy)]
enum Act {
    Create { initial: u32, maximum: u32 },
    Alloc { heap: usize, size: u32, zeroed: bool },
    Resize { block: usize, size: u32, zeroed: bool },
    Free { block: usize },
    Destroy { heap: usize },
}

fn sizes() -> impl Strategy<Value = u32> {
    prop_oneof![0_u32..64, 0_u32..5000, Just(1_100_000)]
}

fn acts() -> impl Strategy<Value = Act> {
    prop_oneof![
        1 => (0_u32..20_000, prop_oneof![Just(0_u32), 8_000_u32..100_000]).prop_map(|(initial, maximum)| Act::Create { initial, maximum }),
        4 => (0_usize..4, sizes(), any::<bool>()).prop_map(|(heap, size, zeroed)| Act::Alloc { heap, size, zeroed }),
        3 => (0_usize..16, sizes(), any::<bool>()).prop_map(|(block, size, zeroed)| Act::Resize { block, size, zeroed }),
        2 => (0_usize..16).prop_map(|block| Act::Free { block }),
        1 => (0_usize..4).prop_map(|heap| Act::Destroy { heap }),
    ]
}

/// ブロックごとの、ヒープのハンドルと中身。
type Model = BTreeMap<u32, (u32, Vec<u8>)>;

/// 中身の見分けが付く模様。
fn pattern(start: u32, len: u32) -> Vec<u8> {
    (0..len).map(|at| start.wrapping_add(at).to_le_bytes()[0] | 1).collect()
}

fn handle_at(heaps: &Heaps, which: usize) -> u32 {
    heaps.made.keys().nth(which).copied().unwrap_or(PROCESS_HEAP)
}

fn run(world: &mut World, model: &mut Model, word: Word, act: Act) {
    let handle = match act {
        Act::Alloc { heap, .. } | Act::Destroy { heap } => handle_at(&world.heaps, heap),
        Act::Create { .. } | Act::Resize { .. } | Act::Free { .. } => PROCESS_HEAP,
    };
    let picked = |model: &Model, at: usize| model.iter().nth(at).map(|(&start, (heap, bytes))| (start, *heap, bytes.clone()));
    let mut arena = world.arena(word);
    match act {
        Act::Create { initial, maximum } => {
            arena.heap_create(Created { options: HEAP_NO_SERIALIZE, initial, maximum }).unwrap();
        }
        Act::Alloc { size, zeroed, .. } => {
            let flags = if zeroed { HEAP_ZERO_MEMORY } else { 0 };
            // 伸びないヒープは足りなければ NULL。
            let start = arena.heap_alloc(Target { heap: handle, flags }, size).unwrap().value;
            if start == 0 {
                return;
            }
            let mut bytes = vec![0; host_len(size)];
            arena.guest().read_into(Va::new(start), &mut bytes).unwrap();
            assert!(!zeroed || bytes.iter().all(|&byte| byte == 0));
            let bytes = pattern(start, size);
            arena.guest().write(Va::new(start), &bytes).unwrap();
            assert_eq!(model.insert(start, (handle, bytes)), None);
        }
        Act::Resize { block, size, zeroed } => {
            let Some((start, heap, old)) = picked(model, block) else { return };
            let flags = if zeroed { HEAP_ZERO_MEMORY } else { 0 };
            let moved = arena.heap_re_alloc(Target { heap, flags }, Reallocated { block: start, size }).unwrap().value;
            if moved == 0 {
                return;
            }
            let mut bytes = vec![0; host_len(size)];
            arena.guest().read_into(Va::new(moved), &mut bytes).unwrap();
            let kept = old.len().min(bytes.len());
            assert_eq!(bytes[..kept], old[..kept]);
            assert!(!zeroed || bytes[kept..].iter().all(|&byte| byte == 0));
            let bytes = pattern(moved, size);
            arena.guest().write(Va::new(moved), &bytes).unwrap();
            model.remove(&start);
            assert_eq!(model.insert(moved, (heap, bytes)), None);
        }
        Act::Free { block } => {
            let Some((start, heap, _)) = picked(model, block) else { return };
            assert_eq!(arena.heap_free(Target { heap, flags: 0 }, start).unwrap().value, TRUE);
            model.remove(&start);
        }
        Act::Destroy { .. } => {
            if handle == PROCESS_HEAP {
                assert!(arena.heap_destroy(handle).is_err());
                return;
            }
            assert_eq!(arena.heap_destroy(handle).unwrap().value, TRUE);
            let gone: Vec<u32> = model.iter().filter(|(_, block)| block.0 == handle).map(|(&start, _)| start).collect();
            for start in gone {
                model.remove(&start);
            }
        }
    }
}

/// 覚えの大きさと中身がモデルと合い、ブロックは境に揃って重ならない。
fn check(world: &mut World, model: &Model, word: Word) {
    let mut end = 0;
    for (&start, (heap, expected)) in model {
        let mut arena = world.arena(word);
        let target = Target { heap: *heap, flags: 0 };
        assert!(start >= end && start.is_multiple_of(align(word).bytes()));
        end = start.wrapping_add(u32::try_from(expected.len()).unwrap());
        assert_eq!(host_len(arena.heap_size(target, start).unwrap().value), expected.len());
        assert_eq!(arena.heap_validate(target, start).unwrap().value, TRUE);
        assert!(expected.is_empty() || arena.heap_validate(target, start.wrapping_add(1)).unwrap().value == FALSE);
        let mut bytes = vec![0; expected.len()];
        arena.guest().read_into(Va::new(start), &mut bytes).unwrap();
        assert_eq!(&bytes, expected);
    }
}

/// `HeapWalk` を端まで進めて、使っているブロックを集める。
fn walked(world: &mut World, heap: u32) -> Vec<u32> {
    let mut arena = world.arena(Word::Narrow);
    let entry = arena.alloc(Which::Process, 28, true).unwrap().unwrap();
    let mut busy = Vec::new();
    while arena.heap_walk(heap, Va::new(entry)).unwrap().value == TRUE {
        let at = u32::from_le_bytes(arena.guest().read(Va::new(entry)).unwrap());
        let flags = u16::from_le_bytes(arena.guest().read(Va::new(entry.wrapping_add(10))).unwrap());
        if flags & 0x0004 != 0 {
            busy.push(at);
        }
    }
    assert!(arena.free(Which::Process, entry).unwrap());
    busy
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(32))]

    #[test]
    fn any_sequence_keeps_the_blocks(steps in prop::collection::vec(acts(), 1..32), wide in any::<bool>(), budget in prop::option::of(0_u32..6)) {
        let word = if wide { Word::Wide } else { Word::Narrow };
        let (mut world, mut model) = (World::default(), Model::new());
        world.machine.kernel.commits = budget;
        for act in steps {
            // 資源が尽きた後の区画の予約は断られる。
            if matches!(act, Act::Create { .. }) && budget.is_some() {
                continue;
            }
            run(&mut world, &mut model, word, act);
            check(&mut world, &model, word);
        }
    }

    #[test]
    fn walking_and_compacting_see_the_heap(sizes in prop::collection::vec(1_u32..200, 1..8), freed in 0_usize..8) {
        let mut world = World::default();
        let mut arena = world.arena(Word::Narrow);
        let made = arena.heap_create(Created { options: 0, initial: 0, maximum: 0 }).unwrap().value;
        let target = Target { heap: made, flags: 0 };
        let mut blocks: Vec<u32> = sizes.iter().map(|&size| arena.heap_alloc(target, size).unwrap().value).collect();
        if freed < blocks.len() {
            arena.heap_free(target, blocks.remove(freed)).unwrap();
        }
        prop_assert!(arena.heap_compact(target).unwrap().value > 0);
        prop_assert_eq!(arena.heaps.which(target).unwrap(), Which::Made(made));
        let strange = [Target { heap: made, flags: 0x10 }, Target { heap: made.wrapping_add(1), flags: 0 }];
        let refused = strange.map(|target| arena.heaps.which(target).is_err());
        prop_assert_eq!(refused, [true, true]);
        prop_assert_eq!(arena.heaps.heap(Which::Made(made)).is_some(), true);
        prop_assert_eq!(arena.heaps.size(Which::Made(made), made), None);
        let mut seen = walked(&mut world, made);
        seen.sort_unstable();
        blocks.sort_unstable();
        prop_assert_eq!(seen, blocks);
    }

    #[test]
    fn resizing_in_place_keeps_the_address(size in 1_u32..100) {
        let mut world = World::default();
        let mut arena = world.arena(Word::Narrow);
        let start = arena.alloc(Which::Process, 200, false).unwrap().unwrap();
        let resizing = Resizing { size, zeroed: false, may_move: false };
        prop_assert_eq!(arena.resize(Which::Process, start, resizing).unwrap(), Some(start));
    }
}
