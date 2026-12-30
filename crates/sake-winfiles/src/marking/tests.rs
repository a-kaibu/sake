//! 名前の読み方と属性を覚える処理の性質。Windows との照合は guest/fileattr.c の縦断試験。

use proptest::prelude::*;
use sake_host::{FoldedPath, HostPath};
use sake_kernel32_core::files::attributes::{Marks, TEMPORARY};
use sake_kernel32_core::files::chars::Chars;
use sake_winapi::args::Flags;
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use super::{Marking, marks_of, remember, set_file_attributes_w};
use crate::path::reading::read_path;
use crate::volume::Kind;
use crate::volume::tests::{NAME, World};
use crate::watches::Kinds;

impl Marking for World {
    fn remembered(&mut self, path: &FoldedPath) -> Option<Marks> {
        self.marks.get(path).copied()
    }

    fn keep(&mut self, path: FoldedPath, marks: Marks) {
        self.marks.insert(path, marks);
    }

    fn adopt(&mut self, _: &HostPath) {}

    fn changed(&mut self, _: &FoldedPath, kinds: Kinds) -> Result<(), Halt> {
        self.changes.push(kinds);
        Ok(())
    }
}

proptest! {
    #[test]
    fn a_wide_name_reads_under_the_current_directory(name in "d[a-z]{0,11}") {
        let mut world = World::new(&name, Ok(Kind::File));
        let (path, _) = read_path(&mut world, Va::new(NAME), Chars::Wide).unwrap().unwrap();
        prop_assert_eq!(path.parts().len(), 2);
    }

    #[test]
    fn attributes_are_kept_and_told_once(name in "d[a-z]{0,11}", bits in any::<u32>(), directory in any::<bool>()) {
        let kind = if directory { Kind::Directory } else { Kind::File };
        let mut world = World::new(&name, Ok(kind));
        let answer = set_file_attributes_w(&mut world, (Va::new(NAME), Flags(bits)));
        if directory && bits & TEMPORARY != 0 {
            prop_assert_eq!(answer, Ok(Answer::fail(WinError::INVALID_PARAMETER, 0)));
            prop_assert!(world.marks.is_empty());
        } else {
            prop_assert_eq!(answer, Ok(Answer::new(1)));
            let (path, marks) = world.marks.iter().next().map(|(path, marks)| (path.clone(), *marks)).unwrap();
            prop_assert_eq!(Some(marks), marks_of(kind, bits));
            // 同じ印をもう一度覚えても、変化は知らせない。
            remember(&mut world, &path, kind, marks).unwrap();
            prop_assert_eq!(world.changes.last(), Some(&Kinds::NONE));
        }
    }
}
