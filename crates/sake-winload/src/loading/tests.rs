//! 任意の DLL の組 (import・置き場・壊れたファイル・DllMain の答え) の任意の読み込みと解放を、別に書いた決まりと比べる。

mod exports;
mod finding;
mod library;
mod tables;
mod world;

use proptest::prelude::*;
use sake_ordered::BTreeSet;
use sake_winapi::args::{Flags, Handle, Hinstance};
use sake_winapi::error::WinError;
use sake_winapi::step::{Answer, Halt};

use super::calls::{FreeLibrary, LoadLibraryA, LoadLibraryExA, LoadLibraryExW, LoadLibraryW};
use library::{Content, Home, Library, file, home_dir};
use world::{World, base};

/// 番号 `index` の DLL の名前。
fn name(index: usize) -> String {
    format!("dll{index}.dll")
}

fn any_library(index: usize) -> impl Strategy<Value = Library> {
    let home = prop_oneof![4 => Just(Home::Root), 2 => Just(Home::Current), 2 => Just(Home::Path), 1 => Just(Home::Beside)];
    let content = prop_oneof![12 => Just(Content::Image), 1 => Just(Content::Absent), 1 => Just(Content::Damaged), 1 => Just(Content::Empty)];
    // 輪を作らないように、番号の小さい DLL だけを import する。
    let needs = proptest::collection::btree_set(0..index.max(1), 0..3).prop_map(move |needs| needs.into_iter().filter(|need| *need < index).collect::<Vec<_>>());
    (home, content, needs, proptest::bool::weighted(0.9), proptest::bool::weighted(0.9)).prop_map(|(home, content, needs, entry, agrees)| {
        // 実行ファイルと同じ所の DLL は、起動のときに中身を読み終えている。
        let (content, needs) = if home == Home::Beside { (Content::Image, Vec::new()) } else { (content, needs) };
        Library { home, content, needs, entry, agrees }
    })
}

fn any_libraries() -> impl Strategy<Value = Vec<Library>> {
    (any_library(0), any_library(1), any_library(2), any_library(3), any_library(4), any_library(5)).prop_map(|(a, b, c, d, e, f)| vec![a, b, c, d, e, f])
}

/// 呼ぶ関数の選び方。どれも同じ読み込みになる。
#[derive(Clone, Copy, Debug)]
enum Way {
    Ansi,
    Wide,
    ExAnsi,
    ExWide,
    /// LOAD_WITH_ALTERED_SEARCH_PATH。
    Altered(bool),
}

#[derive(Clone, Copy, Debug)]
enum Act {
    Load(usize, Way),
    Free(usize),
}

fn any_act() -> impl Strategy<Value = Act> {
    let way = prop_oneof![Just(Way::Ansi), Just(Way::Wide), Just(Way::ExAnsi), Just(Way::ExWide), any::<bool>().prop_map(Way::Altered)];
    prop_oneof![3 => (0usize..6, way).prop_map(|(at, way)| Act::Load(at, way)), 2 => (0usize..6).prop_map(Act::Free)]
}

fn load(world: &mut World, name: &str, way: Way) -> Result<Answer, Halt> {
    match way {
        Way::Ansi => world.load::<LoadLibraryA>(name, |name| (name,)),
        Way::Wide => world.load_wide::<LoadLibraryW>(name, |name| (name,)),
        Way::ExAnsi => world.load::<LoadLibraryExA>(name, |name| (name, Handle(0), Flags(0))),
        Way::ExWide => world.load_wide::<LoadLibraryExW>(name, |name| (name, Handle(0), Flags(0))),
        Way::Altered(false) => world.load::<LoadLibraryExA>(name, |name| (name, Handle(0), Flags(8))),
        Way::Altered(true) => world.load_wide::<LoadLibraryExW>(name, |name| (name, Handle(0), Flags(8))),
    }
}

/// `root` を読み込むのに要る、並びに無い DLL を、import される側から並べる。見つからないか壊れたものがあれば、あり得る最後のエラー。
fn wanted(world: &World, root: usize, altered: bool) -> Result<Vec<usize>, Vec<WinError>> {
    let (mut order, mut errors) = (Vec::new(), Vec::new());
    visit(world, (root, altered.then(|| world.libraries[root].home)), root, &mut order, &mut errors);
    if errors.is_empty() { Ok(order) } else { Err(errors) }
}

fn visit(world: &World, (root, altered): (usize, Option<Home>), at: usize, order: &mut Vec<usize>, errors: &mut Vec<WinError>) {
    if world.modules.named(&name(at)).is_some() || order.contains(&at) {
        return;
    }
    let library = &world.libraries[at];
    // 完全な名前の読み込みは探さない。依存は、altered なら読み込む DLL のディレクトリを、実行ファイルのディレクトリの代わりに見る。
    let found = at == root || match library.home {
        Home::Current | Home::Path => true,
        Home::Root | Home::Beside => altered.is_none_or(|home| home == Home::Root),
    };
    match library.content {
        _ if !found => errors.push(WinError::MOD_NOT_FOUND),
        Content::Absent => errors.push(WinError::MOD_NOT_FOUND),
        Content::Damaged | Content::Empty => errors.push(WinError::BAD_EXE_FORMAT),
        Content::Image => {
            for need in &library.needs {
                visit(world, (root, altered), *need, order, errors);
            }
            order.push(at);
        }
    }
}

/// `names` を、番号の集まりにする。
fn numbers(names: &[String]) -> BTreeSet<usize> {
    (0..6).filter(|index| names.contains(&name(*index))).collect()
}

proptest! {
    /// 読み込みは、要る DLL を import される側から一度ずつ知らせて置くか、置く前か知らせの途中で断って元に戻す。解放は、知らせてから外す。
    /// どの答えの後も錠は空いている。
    #[test]
    fn any_loads_end_as_the_rules_say(libraries in any_libraries(), acts in proptest::collection::vec(any_act(), 1..12)) {
        let mut world = World::new(libraries);
        for act in acts {
            let before = world.counted();
            world.told.clear();
            match act {
                Act::Load(at, way) => {
                    let altered = matches!(way, Way::Altered(_));
                    let library = world.libraries[at].clone();
                    if library.home == Home::Beside && matches!(way, Way::ExWide | Way::Altered(_)) {
                        continue;
                    }
                    let here = world.modules.named(&name(at)).is_some();
                    let expected = wanted(&world, at, altered);
                    let text = if library.home == Home::Beside { name(at) } else { format!("{}{}", home_dir(library.home), name(at)) };
                    let answer = load(&mut world, &text, way)?;
                    match expected {
                        _ if here => {
                            prop_assert_eq!(answer, Answer::new(base(at)));
                            prop_assert!(world.told.is_empty());
                        }
                        Err(errors) => {
                            let error = answer.error.ok_or_else(|| TestCaseError::fail("断らなかった"))?;
                            prop_assert!(answer.value == 0 && errors.contains(&error), "{:?}", answer);
                            prop_assert_eq!(world.counted(), before);
                            prop_assert!(world.told.is_empty());
                        }
                        Ok(order) => {
                            let entries: Vec<usize> = order.iter().copied().filter(|at| world.libraries[*at].entry).collect();
                            let refusing = entries.iter().position(|at| !world.libraries[*at].agrees);
                            let attached: Vec<(usize, u32)> = entries.iter().take(refusing.map_or(entries.len(), |at| at.saturating_add(1))).map(|at| (*at, 1)).collect();
                            prop_assert_eq!(&world.told[..attached.len()], &attached[..]);
                            let rest = world.told[attached.len()..].to_vec();
                            if refusing.is_some() {
                                prop_assert_eq!(answer, Answer::fail(WinError::DLL_INIT_FAILED, 0));
                                prop_assert_eq!(world.counted(), before);
                                let undone: BTreeSet<(usize, u32)> = attached.iter().map(|(at, _)| (*at, 0)).collect();
                                prop_assert_eq!(rest.len(), undone.len());
                                prop_assert_eq!(rest.into_iter().collect::<BTreeSet<_>>(), undone);
                            } else {
                                prop_assert_eq!(answer, Answer::new(base(at)));
                                prop_assert!(rest.is_empty());
                                let after = world.counted();
                                prop_assert_eq!(after.len(), before.len().saturating_add(order.len()));
                                for placed in order {
                                    prop_assert_eq!(after.get(&name(placed)), Some(&(file(&world.libraries, placed), u32::from(placed == at))));
                                }
                            }
                        }
                    }
                }
                Act::Free(at) => {
                    let Some(module) = world.modules.named(&name(at)) else { continue };
                    let base = Hinstance(module.base);
                    if module.usage() == 0 {
                        continue;
                    }
                    let answer = world.run::<FreeLibrary>((base,))?;
                    prop_assert_eq!(answer, Answer::new(1));
                    let left = numbers(&world.counted().into_keys().collect::<Vec<_>>());
                    let gone: BTreeSet<usize> = numbers(&before.keys().cloned().collect::<Vec<_>>()).difference(&left).copied().collect();
                    let told: Vec<(usize, u32)> = gone.iter().filter(|at| world.libraries[**at].entry).map(|at| (*at, 0)).collect();
                    let mut seen = world.told.clone();
                    seen.sort_unstable();
                    prop_assert_eq!(seen, told);
                    prop_assert_eq!(gone.contains(&at), world.modules.named(&name(at)).is_none());
                }
            }
            prop_assert_eq!(world.depth, 0);
        }
    }
}
