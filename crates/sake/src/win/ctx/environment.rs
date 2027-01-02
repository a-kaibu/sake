//! 呼んだプロセスの環境変数と、名前の文字。

use super::{Ctx, DllState};

impl<D: DllState> Ctx<'_, '_, D> {
    /// プロセスの環境変数で UTF-16 の `units` の `%名前%` を展開する。
    ///
    /// # Errors
    ///
    /// ExpandEnvironmentStringsA の扱わない文字。
    pub fn expand_environment(&self, units: &[u16]) -> Result<Vec<u16>, super::super::step::Halt> {
        super::super::kernel32::environ::expand::expanded_units(&self.win.own.kernel32.environment, units, self.win.core.code_page)
    }

    /// 名前の文字と ANSI のコードページ。
    #[must_use]
    pub const fn name_page(&self) -> sake_kernel32_core::files::names::NamePage {
        sake_kernel32_core::files::names::NamePage { region: self.win.core.code_page, kind: self.win.own.kernel32.name_kind }
    }

    /// ASCII の名前 `name` の環境変数の ANSI の値。無ければ `None`。
    ///
    /// # Errors
    ///
    /// 扱わない形の変数。
    pub fn environment_value(&self, name: &[u8]) -> Result<Option<Vec<u8>>, super::super::step::Halt> {
        let value = self.win.own.kernel32.environment.value(name, self.win.core.code_page);
        value.map_err(|reason| super::super::step::Halt::Broken(sake_core::end::Broken::State(reason)))
    }
}
