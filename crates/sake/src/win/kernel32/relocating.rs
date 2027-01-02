//! 移す・写す処理 ([`sake_winfiles::relocating`]) の触る所を、実行の文脈で与える。

use sake_winapi::step::Halt;
use sake_winfiles::relocating::Relocating;

use crate::host::{FileIdentity, FoldedPath, HostPath, Relocation, StorageError};
use crate::svc::files::{Obstacle, Opening};
use crate::win::ctx::{Ctx, DllState};
use crate::win::kernel32::look::{Kind, obstacle_at};
use crate::win::kernel32::mapping::shell::{follow_move, held, held_below};
use crate::win::kernel32::{Kernel32, notify};
use crate::win::step::stopped;

/// 移す・写す関数の触る所。
#[must_use]
pub fn relocating<'a>(ctx: &'a mut Ctx<'_, '_, Kernel32>) -> &'a mut dyn Relocating {
    ctx
}

impl<D: DllState> Relocating for Ctx<'_, '_, D> {
    fn shift(&mut self, from: &HostPath, to: &HostPath, how: Relocation) -> Result<u64, StorageError> {
        self.env().host.relocate(from, to, how)
    }

    fn link(&mut self, existing: &HostPath, name: &HostPath) -> Result<(), StorageError> {
        self.env().host.link(existing, name)
    }

    fn identity(&mut self, path: &HostPath) -> Result<Option<FileIdentity>, StorageError> {
        self.env().host.identify(path)
    }

    fn obstacle(&mut self, path: &FoldedPath, opening: Opening) -> Option<Obstacle> {
        obstacle_at(self, path, opening)
    }

    fn mapped_below(&self, path: &FoldedPath) -> bool {
        held_below(self, path)
    }

    fn mapped(&self, path: &FoldedPath) -> Option<u32> {
        held(self, path)
    }

    fn watching(&self) -> bool {
        !self.core().watches.is_empty()
    }

    fn moved_mapping(&mut self, from: &FoldedPath, to: &FoldedPath) {
        follow_move(&mut self.base(), from, Some(to));
    }

    fn told_move(&mut self, names: (&FoldedPath, &FoldedPath), kind: Kind, replaced: bool, archived: bool) -> Result<(), Halt> {
        let (_, core, env) = self.parts();
        notify::renamed(core, env, names, kind, notify::Move { replaced, archived }).map_err(stopped)
    }

    fn told_copy(&mut self, to: &FoldedPath, before: Option<u64>, len: u64) -> Result<(), Halt> {
        let (_, core, env) = self.parts();
        notify::copied(core, env, to, before, len).map_err(stopped)
    }
}
