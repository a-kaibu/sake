//! 性質の試験の模型が使う、記憶域がメモリの上の木である一つのプロセス ([`SoleDirectories`] に木を足したもの)。

mod relocating;

use sake_host::{Change, FoldedPath, HostPath, Listed, ListedKind, StorageError};
use sake_kernel32_core::codepage::CodePage;
use sake_kernel32_core::environ::Environment;
use sake_kernel32_core::files::attributes::Marks;
use sake_kernel32_core::files::names::NamePage;
use sake_ordered::BTreeMap;
use sake_text::Wtf8;
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Memory};
use sake_winapi::step::Halt;

use super::Searching;
use super::finds::Finds;
use crate::changing::Changing;
use crate::directories::Directories;
use crate::directories::sole::SoleDirectories;
use crate::files::Files;
use crate::looking::stating::Stating;
use crate::marking::Marking;
use crate::path::Ending;
use crate::volume::{Kind, Volumes};
use crate::watches::Kinds;

/// 木にあるもの: 置いた綴りの道筋と種類。
struct Placed {
    path: HostPath,
    kind: Kind,
}

/// 根からの部分 `parts` の道筋。
#[must_use]
pub fn path<S: AsRef<str>>(parts: &[S]) -> HostPath {
    let mut names = Vec::new();
    for part in parts {
        names.push(Wtf8::from(part.as_ref()));
    }
    HostPath::new(names)
}

/// `path` の初めの `depth` 個の部分の道筋。
fn leading(path: &HostPath, depth: usize) -> HostPath {
    HostPath::new(path.parts().iter().take(depth).cloned().collect())
}

/// 記憶域の木と、それを使う一つのプロセス。
pub struct SoleTree<M> {
    /// 昇格しているか。
    pub elevated: bool,
    /// メモリと今のディレクトリ。
    pub process: SoleDirectories<M>,
    /// 根の下にあるもの全て (置いた綴りと種類)。
    placed: BTreeMap<FoldedPath, Placed>,
    marks: BTreeMap<FoldedPath, Marks>,
    files: Files,
    finds: Finds,
}

impl<M: Memory> SoleTree<M> {
    /// メモリが `memory` で、木が空のもの。
    #[must_use]
    pub fn new(memory: M) -> Self {
        SoleTree { elevated: false, process: SoleDirectories::new(memory), placed: BTreeMap::new(), marks: BTreeMap::new(), files: Files::default(), finds: Finds::default() }
    }

    /// `path` にファイルを置く (途中のディレクトリも作る)。
    pub fn place(&mut self, path: &HostPath) {
        self.grow(&leading(path, path.parts().len().saturating_sub(1)));
        self.placed.insert(path.folded(), Placed { path: path.clone(), kind: Kind::File });
    }

    /// `path` までのディレクトリを、無いものだけ作る。
    fn grow(&mut self, path: &HostPath) {
        for depth in 1..=path.parts().len() {
            let part = leading(path, depth);
            let folded = part.folded();
            if !self.placed.contains_key(&folded) {
                self.placed.insert(folded, Placed { path: part, kind: Kind::Directory });
            }
        }
    }

    /// `path` にあるものの種類。
    #[must_use]
    pub fn kind(&self, path: &FoldedPath) -> Option<Kind> {
        if path.parts().is_empty() {
            return Some(Kind::Directory);
        }
        self.placed.get(path).map(|placed| placed.kind)
    }

    /// `path` を置けるか (親がディレクトリか)。
    fn has_parent(&self, path: &FoldedPath) -> bool {
        path.parent().and_then(|parent| self.kind(&parent)) == Some(Kind::Directory)
    }

    /// ディレクトリ `dir` のすぐ下にあるもの。
    fn children(&self, dir: &FoldedPath) -> Vec<Listed> {
        let mut children = Vec::new();
        for placed in self.placed.values() {
            let path = &placed.path;
            if path.folded().parent().as_ref() != Some(dir) {
                continue;
            }
            let kind = if placed.kind == Kind::File { ListedKind::File { len: 0 } } else { ListedKind::Directory };
            if let Some(name) = path.parts().last() {
                children.push(Listed { name: name.clone(), kind });
            }
        }
        children
    }
}

impl<M: Memory> Directories for SoleTree<M> {
    fn guest(&mut self) -> Guest<'_> {
        self.process.guest()
    }

    fn code_page(&self) -> CodePage {
        self.process.code_page()
    }

    fn name_page(&self) -> NamePage {
        self.process.name_page()
    }

    fn current_dir(&self) -> &HostPath {
        self.process.current_dir()
    }

    fn environment(&self) -> &Environment {
        self.process.environment()
    }
}

impl<M: Memory> Volumes for SoleTree<M> {
    fn kind_of(&mut self, path: &HostPath, _: Ending) -> Result<Result<Kind, WinError>, Halt> {
        let path = path.folded();
        Ok(match self.kind(&path) {
            Some(kind) => Ok(kind),
            None if self.has_parent(&path) => Err(WinError::FILE_NOT_FOUND),
            None => Err(WinError::PATH_NOT_FOUND),
        })
    }
}

impl<M: Memory> Marking for SoleTree<M> {
    fn remembered(&mut self, path: &FoldedPath) -> Option<Marks> {
        self.marks.get(path).copied()
    }

    fn keep(&mut self, path: FoldedPath, marks: Marks) {
        self.marks.insert(path, marks);
    }

    fn adopt(&mut self, _: &HostPath) {}

    fn changed(&mut self, _: &FoldedPath, _: Kinds) -> Result<(), Halt> {
        Ok(())
    }
}

impl<M: Memory> Stating for SoleTree<M> {
    fn table(&mut self) -> &mut Files {
        &mut self.files
    }

    fn clock(&mut self) -> u64 {
        1
    }

    fn stored_length(&mut self, path: &HostPath) -> Result<u64, StorageError> {
        match self.kind(&path.folded()) {
            Some(Kind::File) => Ok(0),
            Some(Kind::Directory) => Err(StorageError::IsDirectory),
            None => Err(StorageError::NotFound),
        }
    }
}

impl<M: Memory> Changing for SoleTree<M> {
    fn elevated(&self) -> bool {
        self.elevated
    }

    fn apply(&mut self, path: &HostPath, change: Change) -> Result<(), StorageError> {
        let folded = path.folded();
        let kind = self.kind(&folded);
        match change {
            Change::CreateDirectory => {
                if kind.is_some() {
                    return Err(StorageError::AlreadyExists);
                }
                if !self.has_parent(&folded) {
                    return Err(StorageError::PathNotFound);
                }
                self.grow(path);
            }
            Change::CreateTree => {
                if kind == Some(Kind::File) {
                    return Err(StorageError::AlreadyExists);
                }
                self.grow(path);
            }
            Change::RemoveFile => {
                match kind {
                    None => return Err(StorageError::NotFound),
                    Some(Kind::Directory) => return Err(StorageError::IsDirectory),
                    Some(Kind::File) => {}
                }
                self.placed.remove(&folded);
                self.marks.remove(&folded);
            }
            Change::RemoveDirectory => {
                match kind {
                    None => return Err(StorageError::NotFound),
                    Some(Kind::File) => return Err(StorageError::NotDirectory),
                    Some(Kind::Directory) => {}
                }
                if !self.children(&folded).is_empty() {
                    return Err(StorageError::NotEmpty);
                }
                self.placed.remove(&folded);
                self.marks.remove(&folded);
            }
        }
        Ok(())
    }

    fn created(&mut self, _: &FoldedPath, _: Kind) -> Result<(), Halt> {
        Ok(())
    }

    fn gone(&mut self, _: &FoldedPath, _: Kind) -> Result<(), Halt> {
        Ok(())
    }

    fn unmapped(&mut self, _: &FoldedPath) {}

    fn enter(&mut self, path: HostPath) {
        self.process.enter(path);
    }
}

impl<M: Memory> Searching for SoleTree<M> {
    fn list(&mut self, dir: &HostPath) -> Result<Vec<Listed>, StorageError> {
        let folded = dir.folded();
        let Some(kind) = self.kind(&folded) else {
            return Err(if self.has_parent(&folded) { StorageError::NotFound } else { StorageError::PathNotFound });
        };
        if kind == Kind::File {
            return Err(StorageError::NotDirectory);
        }
        Ok(self.children(&folded))
    }

    fn finds(&mut self) -> &mut Finds {
        &mut self.finds
    }
}
