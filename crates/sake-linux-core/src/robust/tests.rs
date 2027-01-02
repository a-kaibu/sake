use proptest::prelude::*;

use crate::pidns::Shown;
use super::*;

/// 番地ごとの値を持つメモリ。
#[derive(Default)]
struct Words {
    values: sake_ordered::BTreeMap<u64, u64>,
    woken: Vec<u64>,
    reads: u32,
}

impl Memory for Words {
    fn pointer(&mut self, at: u64) -> Option<u64> {
        self.reads = self.reads.saturating_add(1);
        self.values.get(&at).copied()
    }

    fn word(&mut self, at: u64) -> Option<u32> {
        self.values.get(&at).and_then(|value| u32::try_from(*value).ok())
    }

    fn store(&mut self, at: u64, value: u32) -> bool {
        self.values.insert(at, value.into());
        true
    }

    fn wake(&mut self, at: u64) {
        self.woken.push(at);
    }
}

#[test]
fn the_head_has_three_longs() {
    assert_eq!(head(Width::Narrow, 12), Ok(()));
    assert_eq!(head(Width::Long, 24), Ok(()));
    assert_eq!(head(Width::Long, 12), Err(Errno::Invalid));
}

#[test]
fn the_list_is_walked_to_the_head() {
    // 頭 0x100 -> 要素 0x200 -> 要素 0x300 -> 頭。隔たりは 4。途中の要素は 0x400。
    let mut memory = Words::default();
    memory.values.extend([(0x100, 0x200), (0x104, 4), (0x108, 0x400), (0x200, 0x300), (0x300, 0x100)]);
    memory.values.extend([(0x204, 7 | u64::from(WAITERS)), (0x304, 9), (0x404, 0)]);
    release(&mut memory, Width::Narrow, 0x100, Owner(Shown::initial(7)));
    assert_eq!(memory.values.get(&0x204), Some(&u64::from(WAITERS | DIED)));
    assert_eq!(memory.values.get(&0x304), Some(&9));
    assert_eq!(memory.woken, [0x204, 0x404]);
}

#[test]
fn a_list_that_never_returns_is_cut() {
    let mut memory = Words::default();
    memory.values.extend([(0x100, 0x200), (0x104, 4), (0x108, 0), (0x200, 0x200), (0x204, 1)]);
    release(&mut memory, Width::Narrow, 0x100, Owner(Shown::initial(7)));
    assert_eq!(memory.reads, LIMIT + 3);
}

proptest! {
    #[test]
    fn only_the_owned_words_are_marked(value: u32, owner in 1..=OWNER, inherits: bool, pending: bool) {
        let held = Held { inherits, pending };
        let found = death(value, Owner(Shown::initial(owner)), held);
        if value & OWNER == owner {
            let wakes = !inherits && value & WAITERS != 0;
            prop_assert_eq!(found, Death::Mark { value: value & WAITERS | DIED, wakes });
        } else if pending && !inherits && value & OWNER == 0 {
            prop_assert_eq!(found, Death::Wake);
        } else {
            prop_assert_eq!(found, Death::Leave);
        }
    }

    #[test]
    fn only_three_longs_make_a_head(length: u64) {
        let narrow = head(Width::Narrow, length);
        let long = head(Width::Long, length);
        prop_assert_eq!(narrow.is_ok(), length == 12);
        prop_assert_eq!(long.is_ok(), length == 24);
    }

    #[test]
    fn a_walk_changes_only_words_its_owner_holds(values in proptest::array::uniform3(any::<u32>()), owner in 1..=OWNER) {
        let mut memory = Words::default();
        memory.values.extend([(0x100, 0x200), (0x104, 4), (0x108, 0), (0x200, 0x300), (0x300, 0x400), (0x400, 0x100)]);
        let words = [0x204, 0x304, 0x404];
        for (at, value) in words.iter().zip(values) {
            memory.values.insert(*at, value.into());
        }
        release(&mut memory, Width::Narrow, 0x100, Owner(Shown::initial(owner)));
        for (at, value) in words.iter().zip(values) {
            let expected = if value & OWNER == owner { value & WAITERS | DIED } else { value };
            prop_assert_eq!(memory.values.get(at), Some(&u64::from(expected)));
        }
    }
}
