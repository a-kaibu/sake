//! 一時ファイルの名前の処理 ([`sake_winfiles::tempnaming`]) の触る所を、実行の文脈で与える。

use sake_winfiles::tempnaming::TempNaming;

use crate::host::FileToken;
use crate::win::ctx::Ctx;
use crate::win::kernel32::Kernel32;
use crate::win::ticks::tick_count_millis;

/// 一時ファイルの名前を作る関数の触る所。
#[must_use]
pub fn temp_naming<'a>(ctx: &'a mut Ctx<'_, '_, Kernel32>) -> &'a mut dyn TempNaming {
    ctx
}

impl TempNaming for Ctx<'_, '_, Kernel32> {
    fn tick_millis(&self) -> u64 {
        tick_count_millis(self.now())
    }

    fn close_stored(&mut self, file: FileToken) {
        self.env().host.close(file);
    }
}
