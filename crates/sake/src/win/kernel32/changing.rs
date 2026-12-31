//! ディレクトリと削除の処理 ([`sake_winfiles::changing`]) の触る所を、実行の文脈で与える。

use sake_winapi::step::Halt;
use sake_winfiles::changing::Changing;

use crate::host::{Change, FoldedPath, HostPath, StorageError};
use crate::svc::watches::Kinds;
use crate::win::ctx::{Ctx, DllState};
use crate::win::kernel32::look::Kind;
use crate::win::kernel32::mapping::shell::follow_move;
use crate::win::kernel32::{Kernel32, notify};
use crate::win::step::stopped;

/// ディレクトリと削除の関数の触る所。
#[must_use]
pub fn changing<'a>(ctx: &'a mut Ctx<'_, '_, Kernel32>) -> &'a mut dyn Changing {
    ctx
}

impl<D: DllState> Changing for Ctx<'_, '_, D> {
    fn elevated(&self) -> bool {
        self.core().start.elevated
    }

    fn apply(&mut self, path: &HostPath, change: Change) -> Result<(), StorageError> {
        self.env().host.change(path, change)
    }

    fn created(&mut self, path: &FoldedPath, kind: Kind) -> Result<(), Halt> {
        let name = match kind {
            Kind::File => Kinds::FILE_NAME,
            Kind::Directory => Kinds::DIR_NAME,
        };
        let (_, core, env) = self.parts();
        notify::created(core, env, path, name, Kinds::NONE).map_err(stopped)
    }

    fn gone(&mut self, path: &FoldedPath, kind: Kind) -> Result<(), Halt> {
        let (_, core, env) = self.parts();
        notify::removed(core, env, path, kind).map_err(stopped)
    }

    fn unmapped(&mut self, path: &FoldedPath) {
        follow_move(&mut self.base(), path, None);
    }

    fn enter(&mut self, path: HostPath) {
        self.whole().0.own.kernel32.current_dir = path;
    }
}
