//! 偽の世界で、探す順と書き戻しを確かめる。

use proptest::prelude::*;
use sake_host::HostPath;
use sake_kernel32_core::codepage::CodePage;
use sake_kernel32_core::environ::{Environment, Text};
use sake_kernel32_core::files::names::{NameKind, NamePage};
use sake_num::{Absent, OrAbsent as _};
use sake_winapi::args::DataLength;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::portable::WordOut;
use sake_winapi::step::Halt;

use super::{SearchPaths, find, need_current_directory_for_exe_path_a, search_path_a, standard_dirs, system_dirs};
use crate::directories::Directories;
use crate::path::{Ending, current_units};
use crate::testing::{World, path};

struct Finder {
    memory: World,
    current: HostPath,
    environment: Environment,
    present: Vec<String>,
}

fn text_of(path: &HostPath) -> String {
    current_units(path).iter().filter_map(|&unit| char::from_u32(u32::from(unit))).collect()
}

impl Finder {
    fn new(present: &[&str]) -> Self {
        let environment = Environment::default();
        Finder { memory: World::new(0), current: path(&["work"]), environment, present: present.iter().map(|&name| name.to_string()).collect() }
    }

    fn put(&mut self, at: u32, text: &str) -> Va {
        let mut bytes = text.as_bytes().to_vec();
        bytes.push(0);
        crate::testing::store(&mut self.memory.memory, Va::new(at), &bytes);
        Va::new(at)
    }

    fn text(&self, at: u32, length: usize) -> String {
        let mut bytes = vec![0; length];
        crate::testing::load(&self.memory.memory, Va::new(at), &mut bytes);
        String::from_utf8_lossy(&bytes).into_owned()
    }
}

impl Directories for Finder {
    fn guest(&mut self) -> Guest<'_> {
        Guest::sole(&mut self.memory)
    }

    fn code_page(&self) -> CodePage {
        CodePage::Western
    }

    fn name_page(&self) -> NamePage {
        NamePage { region: CodePage::Western, kind: NameKind::default() }
    }

    fn current_dir(&self) -> &HostPath {
        &self.current
    }

    fn environment(&self) -> &Environment {
        &self.environment
    }
}

impl SearchPaths for Finder {
    fn exe_path(&self) -> &[u8] {
        b"C:\\app\\run.exe"
    }

    fn present(&mut self, path: &HostPath, _: Ending) -> Result<bool, Halt> {
        Ok(self.present.contains(&text_of(path)))
    }

    fn system_dll(&self, _: &HostPath) -> bool {
        false
    }
}

fn found(world: &mut Finder, name: &str) -> Option<String> {
    find(world, name.as_bytes()).ok().and_then(Result::ok).map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
}

#[test]
fn names_are_found_in_the_standard_places() {
    let mut world = Finder::new(&["C:\\app\\a", "C:\\work\\a", "C:\\work\\b", "C:\\Windows\\b", "C:\\Windows\\c"]);
    assert_eq!(found(&mut world, "a").as_deref(), Some("C:\\app\\a"));
    assert_eq!(found(&mut world, "b").as_deref(), Some("C:\\work\\b"));
    assert_eq!(found(&mut world, "c").as_deref(), Some("C:\\Windows\\c"));
    assert_eq!(found(&mut world, "d"), None);
    assert_eq!(system_dirs(&world).map(|dirs| dirs.len()).ok(), Some(3));
}

#[test]
fn listed_places_are_searched_in_order() {
    let mut world = Finder::new(&["C:\\two\\f.txt", "C:\\work\\f.txt"]);
    let places = world.put(0x100, "C:\\one;C:\\two;");
    let name = world.put(0x200, "f");
    let extension = world.put(0x300, ".txt");
    let answer = search_path_a(&mut world, (places, name, extension, DataLength(64), Va::new(0x400), WordOut::narrow(Va::new(0))));
    assert_eq!(answer.map(|answer| answer.value).ok(), Some(12));
    assert_eq!(world.text(0x400, 12), "C:\\two\\f.txt");
}

#[test]
fn need_current_directory_follows_the_separator() {
    let mut world = Finder::new(&[]);
    let plain = world.put(0x100, "a.exe");
    let answer = need_current_directory_for_exe_path_a(&mut world, (plain,));
    assert_eq!(answer.map(|answer| answer.value).ok(), Some(1));
}

proptest! {
    /// 在る名前はどれも、現在のディレクトリの下の名前で見つかる。
    #[test]
    fn present_names_are_found(name in "d[a-z]{0,7}") {
        let mut world = Finder::new(&[]);
        world.present.push(format!("C:\\work\\{name}"));
        prop_assert_eq!(found(&mut world, &name), Some(format!("C:\\work\\{name}")));
        prop_assert_eq!(found(&mut world, "Z-missing").map(|_| ()).absent_default(Absent::Omitted), ());
    }

    /// 実行ファイルのディレクトリと現在のディレクトリの後に、システムのディレクトリと `PATH` の項目が順に続く。
    #[test]
    fn standard_places_follow_the_path_variable(names in proptest::collection::vec("d[a-z]{0,7}", 0..4)) {
        let mut world = Finder::new(&[]);
        let value = names.iter().map(|name| format!("C:\\{name}")).collect::<Vec<_>>().join(";");
        let text = |text: &str| Text::from_bytes(text.as_bytes().to_vec(), CodePage::Western).map_err(TestCaseError::fail);
        world.environment.set(text("PATH")?, Some(text(&value)?), CodePage::Western).map_err(TestCaseError::fail)?;
        let system = system_dirs(&world).map_err(|_| TestCaseError::fail("system"))?;
        let all = standard_dirs(&world).map_err(|_| TestCaseError::fail("standard"))?;
        prop_assert_eq!(system.len(), names.len().saturating_add(3));
        prop_assert_eq!(all.get(..2), Some(&[path(&["app"]), path(&["work"])][..]));
        prop_assert_eq!(all.get(2..), Some(system.as_slice()));
    }
}
