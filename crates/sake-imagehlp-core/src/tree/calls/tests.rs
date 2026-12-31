//! ディレクトリの 2 つの関数の性質。Windows との照合は guest/treefind.c の縦断試験。

use proptest::prelude::*;
use sake_host::HostPath;
use sake_ordered::BTreeMap;
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};
use sake_winfiles::searching::sole::{SoleTree, path};
use sake_winfiles::volume::Kind;

use super::{make_sure_directory_path_exists, search_tree_for_file};

const ROOT: u32 = 0x1000;
const NAME: u32 = 0x2000;
const OUT: u32 = 0x3000;

/// 文字列 `texts` を置き、出力先を 0xCC で埋めたメモリ。
fn memory(texts: &[(u32, &str)]) -> BTreeMap<u32, u8> {
    let mut memory: BTreeMap<u32, u8> = (OUT..).take(0x200).map(|at| (at, 0xCC)).collect();
    for (at, text) in texts {
        memory.extend((*at..).zip(text.bytes().chain([0])));
    }
    memory
}

fn parts() -> impl Strategy<Value = Vec<String>> {
    proptest::collection::vec("d[a-z]{1,3}", 1..5)
}

/// `name` を渡した MakeSureDirectoryPathExists の答えと、終わった後の `asked` の種類。`file` があれば先に置く。
fn made(name: &str, file: Option<&HostPath>, asked: &HostPath) -> (Result<Answer, Halt>, Option<Kind>) {
    let mut memory = memory(&[(ROOT, name)]);
    let mut tree = SoleTree::new(&mut memory);
    if let Some(file) = file {
        tree.place(file);
    }
    let answer = make_sure_directory_path_exists(&mut tree, (Va::new(ROOT),));
    (answer, tree.kind(&asked.folded()))
}

proptest! {
    #[test]
    fn every_directory_before_the_last_separator_is_made(parts in parts(), tail in "[a-z]{0,3}") {
        let dir = path(&parts);
        let name = format!("{}\\{tail}", parts.join("\\"));
        prop_assert_eq!(made(&name, None, &dir), (Ok(Answer::fail(WinError::FILE_NOT_FOUND, 1)), Some(Kind::Directory)));
        let inside = path(&[parts.clone(), vec![String::from("x")]].concat());
        prop_assert_eq!(made(&name, Some(&inside), &dir), (Ok(Answer::new(1)), Some(Kind::Directory)));
        prop_assert_eq!(made(&name, Some(&dir), &dir), (Ok(Answer::new(0)), Some(Kind::File)));
    }

    #[test]
    fn a_placed_file_is_found_with_its_path(parts in parts(), name in "f[a-z]{1,3}", written in any::<bool>()) {
        let mut memory = memory(&[(ROOT, "C:\\"), (NAME, &name)]);
        let mut tree = SoleTree::new(&mut memory);
        tree.place(&path(&[parts.clone(), vec![name.clone()]].concat()));
        let out = if written { OUT } else { 0 };
        let answer = search_tree_for_file(&mut tree, (Va::new(ROOT), Va::new(NAME), Va::new(out)));
        prop_assert_eq!(answer, Ok(Answer::fail(WinError::SUCCESS, 1)));
        let wanted = format!("C:\\{}\\{name}\0", parts.join("\\"));
        let read = memory.range(OUT..).take(wanted.len()).map(|(_, byte)| *byte).collect::<Vec<u8>>();
        prop_assert_eq!(read == wanted.as_bytes(), written);
    }

    #[test]
    fn nothing_found_leaves_an_empty_text(name in "f[a-z]{1,3}") {
        let mut memory = memory(&[(ROOT, "C:\\"), (NAME, &name)]);
        let answer = search_tree_for_file(&mut SoleTree::new(&mut memory), (Va::new(ROOT), Va::new(NAME), Va::new(OUT)));
        prop_assert_eq!(answer, Ok(Answer::fail(WinError::NO_MORE_FILES, 0)));
        prop_assert_eq!((memory.get(&OUT), memory.get(&OUT.saturating_add(1))), (Some(&0), Some(&0xCC)));
    }
}
