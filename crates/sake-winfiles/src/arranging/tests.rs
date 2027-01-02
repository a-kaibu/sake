//! 記憶域の木が一つのプロセスの上での性質。Windows との照合は guest/shfileop.c・guest/shfileop2.c の縦断試験。

use proptest::prelude::*;
use sake_host::{Change, FileToken, HostPath};
use sake_kernel32_core::codepage::ansi;
use sake_kernel32_core::files::attributes::{Attributes, Marks, READONLY};
use sake_winapi::alloc::SoleHeap;
use sake_winapi::encoding::Encoding;
use sake_winapi::guest::Va;

use super::{Arranging, Child, Denied, change, children, copy, find, matching, read_names, resolve, shift, unprotect};
use crate::directories::Directories as _;
use crate::files::{Access, Opening, Share};
use crate::looking::stating::Stating as _;
use crate::marking::Marking as _;
use crate::path::ntfs_order;
use crate::relocating::Pair;
use crate::searching::sole::{SoleTree, path};
use crate::volume::Kind;

const LIST: u32 = 0x6000;

fn units(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

fn tree(files: &[HostPath]) -> SoleTree<SoleHeap> {
    let mut tree = SoleTree::new(SoleHeap::new());
    for file in files {
        tree.place(file);
    }
    tree
}

proptest! {
    #[test]
    fn a_list_is_read_up_to_the_empty_name(names in proptest::collection::vec("[a-zà-ö]{1,12}", 0..5), wide in any::<bool>()) {
        let mut tree = tree(&[]);
        let encoding = if wide { Encoding::Wide } else { Encoding::Ansi };
        let mut bytes = Vec::new();
        for name in names.iter().map(String::as_str).chain([""]) {
            match encoding {
                Encoding::Wide => bytes.extend(units(name).into_iter().chain([0]).flat_map(u16::to_le_bytes)),
                Encoding::Ansi => {
                    bytes.extend(ansi(&units(name), tree.code_page()).unwrap());
                    bytes.push(0);
                }
            }
        }
        tree.process.memory.guest().write(Va::new(LIST), &bytes)?;
        let expected: Vec<Vec<u16>> = names.iter().map(|name| units(name)).collect();
        prop_assert_eq!(read_names(&mut tree, Va::new(LIST), encoding)?, expected);
        prop_assert!(read_names(&mut tree, Va::new(0), encoding).is_err());
    }

    #[test]
    fn a_name_is_read_from_its_base(base in "b[a-z]{0,7}", name in "d[a-z]{0,7}") {
        let base = path(&[&base]);
        prop_assert_eq!(resolve(&units(&name), &base)?, base.child(name.as_str().into()));
        prop_assert_eq!(resolve(&units(&format!("C:\\{name}")), &base)?, path(&[&name]));
    }

    #[test]
    fn children_come_in_the_order_of_ntfs(names in proptest::collection::hash_set("[a-z_]{1,6}", 1..8), initial in "[a-z]") {
        let files: Vec<HostPath> = names.iter().map(|name| path(&["d", name])).collect();
        let mut tree = tree(&files);
        let all = children(&mut tree, &path(&["d"]))?;
        prop_assert_eq!(all.len(), names.len());
        prop_assert!(all.iter().map(|child| ntfs_order(&child.name)).is_sorted());
        let found = matching(&mut tree, &units(&format!("C:\\d\\{initial}*")))?;
        let expected: Vec<HostPath> = all.into_iter().filter(|child: &Child| child.name.as_str().unwrap().starts_with(&initial)).map(|child| path(&["d"]).child(child.name)).collect();
        prop_assert_eq!(found.into_iter().map(|one| one.path).collect::<Vec<_>>(), expected);
    }

    #[test]
    fn a_copy_and_a_move_arrange_the_tree(from in "a[a-z]{0,5}", to in "b[a-z]{0,5}", over in any::<bool>(), moved in any::<bool>()) {
        let pair = Pair { from: path(&["d", &from]), to: path(&["d", &to]) };
        let mut tree = tree(core::slice::from_ref(&pair.from));
        if over {
            tree.place(&pair.to);
        }
        let arrange: fn(&mut dyn Arranging, &Pair) -> _ = if moved { shift } else { copy };
        prop_assert_eq!(arrange(&mut tree, &pair)?, Ok(()));
        prop_assert_eq!(find(&mut tree, &pair.to)?, Some(Kind::File));
        prop_assert_eq!(find(&mut tree, &pair.from)?, (!moved).then_some(Kind::File));
    }

    /// 誰とも共有しないハンドルが塞ぐ変更は、塞いだ所を答えて木を変えない。
    #[test]
    fn a_held_file_tells_which_side_is_held(source in any::<bool>(), moved in any::<bool>()) {
        let pair = Pair { from: path(&["d", "a"]), to: path(&["d", "b"]) };
        let mut tree = tree(&[pair.from.clone(), pair.to.clone()]);
        let held = if source { &pair.from } else { &pair.to };
        let alone = Opening { access: Access::READ, share: Share { read: false, write: false, delete: false }, vanishes: false };
        tree.table().insert(FileToken(1), held.folded(), alone, 0);
        let arrange: fn(&mut dyn Arranging, &Pair) -> _ = if moved { shift } else { copy };
        let expected = match (source, moved) {
            (true, _) => Denied::Source,
            (false, true) => Denied::Replaced,
            (false, false) => Denied::Target,
        };
        prop_assert_eq!(arrange(&mut tree, &pair)?, Err(expected));
        prop_assert_eq!(find(&mut tree, &pair.from)?, Some(Kind::File));
        prop_assert_eq!(find(&mut tree, &pair.to)?, Some(Kind::File));
    }

    #[test]
    fn a_protected_file_is_removed_once_unprotected(name in "a[a-z]{0,5}", protected in any::<bool>()) {
        let file = path(&[&name]);
        let mut tree = tree(core::slice::from_ref(&file));
        if protected {
            tree.keep(file.folded(), Marks::File(Attributes::set(READONLY)));
        }
        prop_assert_eq!(change(&mut tree, &file, Change::RemoveFile)?, if protected { Err(Denied::Other) } else { Ok(()) });
        unprotect(&mut tree, &file);
        prop_assert_eq!(change(&mut tree, &file, Change::RemoveFile)?, if protected { Ok(()) } else { Err(Denied::Other) });
        prop_assert_eq!(find(&mut tree, &file)?, None);
    }
}
