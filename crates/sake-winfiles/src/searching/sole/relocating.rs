//! 模型の木の中で、ものを移し、写す。

use crate::relocating::Move;
use sake_host::{FileIdentity, FoldedPath, HostPath, Relocate, Relocation, StorageError};
use sake_num::{Absent, OrAbsent as _};
use sake_winapi::guest::Memory;
use sake_winapi::step::Halt;

use super::{Placed, SoleTree};
use crate::files::{Obstacle, Opening};
use crate::relocating::Relocating;
use crate::volume::Kind;

impl<M: Memory> SoleTree<M> {
    /// `from` と、その下にあるもの全てを `to` へ付け替える。
    fn carry(&mut self, from: &HostPath, to: &HostPath) {
        let folded = from.folded();
        let mut moving = Vec::new();
        for path in self.placed.keys() {
            if path.parts().starts_with(folded.parts()) {
                moving.push(path.clone());
            }
        }
        let mut carried = Vec::new();
        for path in moving {
            let marks = self.marks.remove(&path);
            if let Some(placed) = self.placed.remove(&path) {
                carried.push((placed, marks));
            }
        }
        for (placed, marks) in carried {
            let mut parts = to.parts().to_vec();
            parts.extend_from_slice(placed.path.parts().get(from.parts().len()..).absent_default(Absent::PastEnd));
            let path = HostPath::new(parts);
            if let Some(marks) = marks {
                self.marks.insert(path.folded(), marks);
            }
            self.placed.insert(path.folded(), Placed { path, kind: placed.kind });
        }
    }
}

impl<M: Memory> Relocating for SoleTree<M> {
    fn shift(&mut self, from: &HostPath, to: &HostPath, how: Relocation) -> Result<u64, StorageError> {
        let (source, target) = (from.folded(), to.folded());
        let Some(kind) = self.kind(&source) else { return Err(StorageError::NotFound) };
        if !self.has_parent(&target) {
            return Err(StorageError::PathNotFound);
        }
        if source != target {
            match self.kind(&target) {
                Some(Kind::Directory) => return Err(StorageError::AccessDenied),
                Some(Kind::File) if !how.replace => return Err(StorageError::AlreadyExists),
                Some(Kind::File) | None => {}
            }
        }
        match how.how {
            Relocate::Move => self.carry(from, to),
            Relocate::Copy | Relocate::Reserve if kind == Kind::Directory => return Err(StorageError::IsDirectory),
            Relocate::Copy | Relocate::Reserve => self.place(to),
        }
        Ok(0)
    }

    fn link(&mut self, existing: &HostPath, name: &HostPath) -> Result<(), StorageError> {
        self.shift(existing, name, Relocation { how: Relocate::Copy, replace: false }).map(|_| ())
    }

    fn identity(&mut self, _: &HostPath) -> Result<Option<FileIdentity>, StorageError> {
        Ok(None)
    }

    fn obstacle(&mut self, path: &FoldedPath, opening: Opening) -> Option<Obstacle> {
        self.files.name_obstacle(path, opening)
    }

    fn mapped_below(&self, _: &FoldedPath) -> bool {
        false
    }

    fn mapped(&self, _: &FoldedPath) -> Option<u32> {
        None
    }

    fn watching(&self) -> bool {
        false
    }

    fn moved_mapping(&mut self, _: &FoldedPath, _: &FoldedPath) {}

    fn told_move(&mut self, _: (&FoldedPath, &FoldedPath), _: Kind, _: Move) -> Result<(), Halt> {
        Ok(())
    }

    fn told_copy(&mut self, _: &FoldedPath, _: Option<u64>, _: u64) -> Result<(), Halt> {
        Ok(())
    }
}
