//! 検索の処理 ([`sake_winfiles::searching`]) の触る所を、実行の文脈で与える。

use sake_winfiles::searching::Searching;
use sake_winfiles::searching::finds::Finds;

use crate::host::{HostPath, Listed, StorageError};
use crate::win::ctx::Ctx;
use crate::win::kernel32::Kernel32;

/// 検索する関数の触る所。
#[must_use]
pub fn searching<'a>(ctx: &'a mut Ctx<'_, '_, Kernel32>) -> &'a mut dyn Searching {
    ctx
}

impl Searching for Ctx<'_, '_, Kernel32> {
    fn list(&mut self, dir: &HostPath) -> Result<Vec<Listed>, StorageError> {
        self.env().host.list(dir)
    }

    fn finds(&mut self) -> &mut Finds {
        &mut self.dll_mut().finds
    }
}
