//! 長い名前と短い名前の処理 ([`sake_winfiles::longname`]) の触る所を、呼び出しの文脈にする。

pub use sake_winfiles::longname::{LongNames, get_long_path_name_a, get_long_path_name_w, get_short_path_name_a, get_short_path_name_w, stored_name};
use sake_winapi::step::Halt;

use crate::host::HostPath;
use crate::text::Wtf8;
use crate::win::ctx::Ctx;
use crate::win::kernel32::Kernel32;

/// 呼び出しの文脈を、長い名前と短い名前の処理の触る所にする。
pub fn long_names<'a>(ctx: &'a mut Ctx<'_, '_, Kernel32>) -> &'a mut dyn LongNames {
    ctx
}

impl LongNames for Ctx<'_, '_, Kernel32> {
    fn names(&mut self, dir: &HostPath) -> Result<Vec<Wtf8>, Halt> {
        let listed = self.env().host.list(dir).map_err(Halt::Storage)?;
        Ok(listed.into_iter().map(|entry| entry.name).collect())
    }
}
