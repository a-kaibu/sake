//! 読み込みと解放の任意の列を、別に書いた数え方と比べる。

use sake_winapi::word::Word;
use proptest::prelude::*;
use sake_winapi::args::Hinstance;
use sake_winapi::step::Halt;

use super::leaving::tests::any_edges;
use super::{Counting, Modules, Placed};
use sake_kernel32_core::ledger::present::STAYS;

/// 番号 `index` の DLL の名前。
fn name(index: usize) -> String {
    format!("dll{index}.dll")
}

/// 番号 `index` の DLL の基底。
fn base(index: usize) -> Hinstance {
    Hinstance(u32::try_from(index).unwrap_or(0).saturating_add(1).saturating_mul(0x1_0000))
}

/// 番号 `index` の、`needs` を import する DLL。
fn placed(index: usize, needs: &[usize]) -> Placed {
    Placed { name: name(index), path: format!("C:\\{}", name(index)), base: base(index).0, entry: None, needs: needs.iter().copied().map(name).collect(), word: Word::Narrow }
}

/// 最後の番号が 7 の DLL だけは放さない。
fn stays(name: &str) -> bool {
    name == "dll7.dll"
}

#[derive(Clone, Copy, Debug)]
enum Act {
    Load(usize),
    Count(usize, Counting),
    Release(usize),
    Silence(usize),
    Adopt(usize, bool),
}

fn any_act() -> impl Strategy<Value = Act> {
    let counting = prop_oneof![5 => Just(Counting::Added), 1 => Just(Counting::Pinned), 2 => Just(Counting::Unchanged)];
    prop_oneof![4 => (0usize..8).prop_map(Act::Load), 3 => (0usize..8, counting).prop_map(|(at, counting)| Act::Count(at, counting)), 6 => (0usize..8).prop_map(Act::Release), 1 => (0usize..8).prop_map(Act::Silence), 1 => (0usize..8, any::<bool>()).prop_map(|(at, fresh)| Act::Adopt(at, fresh))]
}

/// 別に書いた、DLL 一つの様子。
#[derive(Clone, Copy, Debug, Default)]
struct Kept {
    here: bool,
    pinned: bool,
    loads: u32,
    silent: bool,
}

/// `from` から import を辿って着く、並びに無い DLL を、import される側から並べる。
fn bring(graph: &[Vec<usize>], kept: &[Kept], from: usize, out: &mut Vec<usize>) {
    if kept[from].here || out.contains(&from) {
        return;
    }
    for target in &graph[from] {
        bring(graph, kept, *target, out);
    }
    out.push(from);
}

proptest! {
    /// 任意の列の後で、残る DLL・数・外れた DLL が、根から辿った答えと同じになる。
    #[test]
    fn any_loads_and_frees_keep_the_counted_modules(graph in proptest::collection::vec(proptest::collection::vec(0usize..8, 0..3), 8), acts in proptest::collection::vec(any_act(), 0..40)) {
        // 輪を作らないように、番号の小さい DLL だけを import する。
        let graph: Vec<Vec<usize>> = graph.into_iter().enumerate().map(|(at, needs)| needs.into_iter().filter(|need| *need < at).collect()).collect();
        let mut modules = Modules::default();
        let mut kept = [Kept::default(); 8];
        for act in acts {
            match act {
                Act::Load(at) => {
                    if kept[at].here {
                        modules.count(base(at), Counting::Added)?;
                        kept[at].loads = kept[at].loads.saturating_add(u32::from(!kept[at].pinned));
                    } else {
                        let first = modules.len();
                        let mut fresh = Vec::new();
                        bring(&graph, &kept, at, &mut fresh);
                        for index in &fresh {
                            modules.add(placed(*index, &graph[*index]), *index);
                            kept[*index] = Kept { here: true, pinned: *index == 7, loads: u32::from(*index == at), silent: false };
                        }
                        let names = modules.brought(first, &name(at), &["ddraw".to_owned()], stays);
                        prop_assert_eq!(names, fresh.into_iter().map(name).collect::<Vec<_>>());
                        prop_assert_eq!(modules.named(&name(at)).map(|module| module.tables().len()), Some(1));
                    }
                }
                Act::Count(at, counting) => {
                    let counted = modules.count(base(at), counting);
                    prop_assert_eq!(counted.is_ok(), kept[at].here);
                    if kept[at].here {
                        kept[at].loads = kept[at].loads.saturating_add(u32::from(counting == Counting::Added && !kept[at].pinned));
                        kept[at].pinned |= counting == Counting::Pinned;
                    }
                }
                Act::Release(at) => {
                    let released = modules.release(base(at));
                    if !kept[at].here {
                        prop_assert!(matches!(released, Err(Halt::Broken(_))));
                        continue;
                    }
                    if kept[at].pinned || kept[at].loads == 0 {
                        prop_assert!(released?.names().is_empty());
                    } else {
                        kept[at].loads = kept[at].loads.saturating_sub(1);
                        // 番号の大きい DLL から見て、根か、残る DLL に import されるものが残る。
                        let mut stay = [false; 8];
                        for index in (0..8).rev() {
                            stay[index] = kept[index].here && (kept[index].pinned || kept[index].loads != 0 || (0..8).any(|from| stay[from] && graph[from].contains(&index)));
                        }
                        let leaving = released?;
                        let mut names = leaving.names().to_vec();
                        let (seen, unseen) = leaving.told(&[name(0), name(3), name(6)]);
                        let third = |name: &&String| ["dll0.dll", "dll3.dll", "dll6.dll"].contains(&name.as_str());
                        prop_assert_eq!(seen.names().iter().collect::<Vec<_>>(), names.iter().filter(third).collect::<Vec<_>>());
                        prop_assert_eq!(unseen.iter().collect::<Vec<_>>(), names.iter().filter(|name| !third(name)).collect::<Vec<_>>());
                        for name in &names {
                            prop_assert!(modules.remove(name).is_some_and(|module| module.name == *name));
                        }
                        names.sort_unstable();
                        prop_assert_eq!(names, (0..8).filter(|index| kept[*index].here && !stay[*index]).map(name).collect::<Vec<_>>());
                        for index in 0..8 {
                            kept[index].here = stay[index];
                        }
                    }
                }
                Act::Silence(at) => {
                    prop_assert_eq!(modules.silence(base(at)).is_ok(), kept[at].here);
                    kept[at].silent = true;
                }
                Act::Adopt(at, fresh) => {
                    let tables = modules.named(&name(at)).map(|module| module.tables().to_vec());
                    let adopted = modules.adopt(&name(at), fresh.then(|| "C:\\com".to_owned()));
                    prop_assert_eq!(adopted, tables.map(|tables| if fresh { tables } else { Vec::new() }));
                    kept[at].pinned = true;
                    if let Some(module) = modules.named(&name(at)).filter(|_| fresh) {
                        prop_assert!(module.path == "C:\\com" && module.tables().is_empty());
                    }
                }
            }
            for (index, kept) in kept.iter().enumerate() {
                let found = modules.based(base(index));
                prop_assert_eq!(found.is_some(), kept.here);
                if let Some(module) = found {
                    prop_assert_eq!((module.image, module.usage(), module.thread_calls()), (index, if kept.pinned { STAYS } else { kept.loads }, !kept.silent));
                }
            }
        }
    }

    /// 新しい DLL の番号は、前の番号の続きから、`roots` から幅優先に辿った順。
    #[test]
    fn new_modules_are_numbered_breadth_first(edges in any_edges(8), old in 0usize..4, roots in proptest::collection::vec(0usize..8, 0..3)) {
        let mut modules = Modules::default();
        for (index, edge) in edges.iter().enumerate() {
            modules.add(placed(index, &edge.targets), ());
            if index < old {
                modules.number_from(vec![name(index)])?;
            }
        }
        let numbers = |modules: &Modules<()>| modules.iter().map(super::Module::number).collect::<Vec<_>>();
        let before = numbers(&modules);
        modules.number_from(roots.iter().copied().map(name).collect())?;
        let after = numbers(&modules);
        // 一段ずつ、段の中では import の順に広げる。
        let mut wanted = before.clone();
        let mut level = roots;
        while !level.is_empty() {
            let mut next = Vec::new();
            for at in level {
                if wanted.get(at) == Some(&0) {
                    wanted[at] = wanted.iter().max().copied().unwrap_or(0).saturating_add(1);
                    next.extend(edges[at].targets.iter().copied());
                }
            }
            level = next;
        }
        prop_assert_eq!(after, wanted);
    }
}
