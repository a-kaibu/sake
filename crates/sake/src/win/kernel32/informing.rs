//! 開いたファイルの情報の関数 ([`sake_winfiles::info`]) の触る所を、実行の文脈で与える。

use sake_kernel32_core::files::attributes::Marks;
use sake_kernel32_core::sync::EndKey;
use sake_winfiles::info::Informing;

use crate::host::FoldedPath;
use crate::win::ctx::Ctx;
use crate::win::kernel32::Kernel32;
use crate::win::kernel32::look::marks_of_name;
use crate::win::kernel32::stat::file_time;
use crate::win::step::Halt;

/// 情報の関数の触る所。
#[must_use]
pub fn informing<'a>(ctx: &'a mut Ctx<'_, '_, Kernel32>) -> &'a mut dyn Informing {
    ctx
}

impl Informing for Ctx<'_, '_, Kernel32> {
    fn marks(&mut self, path: &FoldedPath) -> Option<Marks> {
        marks_of_name(self, path)
    }

    fn now(&mut self) -> u64 {
        file_time(self)
    }

    fn links(&mut self, path: &FoldedPath) -> Result<Option<u32>, Halt> {
        let path = path.clone().into_path();
        Ok(self.env().host.identify(&path).map_err(Halt::Storage)?.map(|identity| identity.links))
    }

    fn watched(&self) -> bool {
        !self.core().watches.is_empty()
    }

    fn pipe_number(&self, end: EndKey) -> Option<u64> {
        self.dll().pipes.number(end)
    }
}
