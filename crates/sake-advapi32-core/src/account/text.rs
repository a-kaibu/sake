//! 引く名前の文字列 (A 版と W 版)。

#[cfg(test)]
mod tests;

use sake_num::{Absent, OrAbsent as _};
use sake_winapi::alloc::Blocks;
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::Halt;

use super::MACHINE_NAME;
use crate::cases::Advapi32Case;

/// 機械と利用者の名前の長さの上限 (これより長い名前はどれでもない)。
const LONGEST_NAME: usize = 1024;

/// 文字の形。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Chars {
    /// ANSI。
    Ansi,
    /// UTF-16。
    Wide,
}

impl Chars {
    /// ASCII の文字列 `text` と終わりの 0 のバイト。
    ///
    /// # 契約
    /// - 後: この形の文字の並び @test(a_text_is_read_back)
    #[must_use]
    pub fn bytes(self, text: &str) -> Vec<u8> {
        let units = text.bytes().chain([0]);
        match self {
            Self::Ansi => units.collect(),
            Self::Wide => units.flat_map(|byte| u16::from(byte).to_le_bytes()).collect(),
        }
    }

    /// 番地 `at` の文字列。長すぎるか、対になっていないサロゲートがあれば `None` (どの名前でもない)。
    ///
    /// # 契約
    /// - 拒む: 読めない番地は `Fault`
    /// - 後: 0 の前までの文字 @test(a_text_is_read_back)
    ///
    /// # Errors
    ///
    /// 上の拒むもの。
    pub fn text(self, guest: &mut Guest<'_>, at: Va) -> Result<Option<String>, Halt> {
        Ok(match self {
            Self::Ansi => guest.c_string(at, LONGEST_NAME)?.map(|bytes| bytes.into_iter().map(char::from).collect()),
            Self::Wide => guest.wide_string(at, LONGEST_NAME)?.and_then(|units| units.into_iter().map(|unit| char::from_u32(u32::from(unit))).collect()),
        })
    }

    /// 引く機械 `system` がこの機械かを確かめる。NULL・空・機械の名前 (前の `\\` はあってもよい) はこの機械。
    ///
    /// # 契約
    /// - 拒む: 別の機械。読めない番地は `Fault`
    /// - 後: 機械を名前で指すと、成功しても最後のエラーは ERROR_ENVVAR_NOT_FOUND に変わる @test(only_this_machine_is_asked) @test(sake::guests accounts::the_default_host_matches_windows)
    pub(super) fn this_machine(self, machine: &mut dyn Blocks, system: Va) -> Result<(), Halt> {
        if system.get() == 0 {
            return Ok(());
        }
        let process = machine.process();
        let other = Halt::Refused(Advapi32Case::OtherSystem.into());
        let name = self.text(&mut Guest::new(machine, process), system)?.ok_or(other)?;
        if name.is_empty() {
            return Ok(());
        }
        if !name.strip_prefix("\\\\").absent(Absent::Omitted, &name).eq_ignore_ascii_case(MACHINE_NAME) {
            return Err(other);
        }
        machine.keep_error(WinError::ENVVAR_NOT_FOUND)
    }
}
