//! 頼まれて起こした子のことを、ShellExecuteEx の SHELLEXECUTEINFO に答える (guest/runas.golden・guest/x64runas.golden)。

use sake_winapi::guest::Guest;
use sake_winapi::portable::ShellExecuteAt;
use sake_winapi::step::{Halt, refuse_fault};
use sake_winapi::word::Word;

use crate::cases::Kernel32Case;

/// 起こすのを頼んだ結果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// 起こした。hProcess に書くのはこのハンドル。
    Started(u32),
    /// ファイルが無い。
    Missing,
    /// 動詞の登録が無い。
    Unassociated,
    /// cbSize が違う (hProcess は書かない)。
    Denied,
}

impl Outcome {
    /// hInstApp の値。`ShellExecute` はこの値を返す。
    ///
    /// # 契約
    /// - 後: 起こせば 0x2A (guest/runas.golden の plain.instance)、無いファイルは SE_ERR_FNF の 2 (missing.instance)、登録の無い動詞は
    ///   SE_ERR_NOASSOC の 31、cbSize の違う構造体は SE_ERR_ACCESSDENIED の 5 (guest/shellmask.golden) @kani(shell_execute_answer)
    #[must_use]
    pub const fn instance(self) -> u32 {
        match self {
            Outcome::Started(_) => 0x2A,
            Outcome::Missing => 2,
            Outcome::Unassociated => 31,
            Outcome::Denied => 5,
        }
    }

    /// 書くなら hProcess の値。
    ///
    /// # 契約
    /// - 後: 起こせばそのハンドル、起こせなければ 0、[`Outcome::Denied`] は書かない @kani(shell_execute_answer)
    #[must_use]
    pub const fn process(self) -> Option<u32> {
        match self {
            Outcome::Started(handle) => Some(handle),
            Outcome::Missing | Outcome::Unassociated => Some(0),
            Outcome::Denied => None,
        }
    }

    /// SHELLEXECUTEINFO `info` に hInstApp と hProcess を書く。どちらも番地の幅の欄。
    ///
    /// # 契約
    /// - 後: hInstApp (32、x64 は 56) と hProcess (56、x64 は 104) へ書く (guest/runas.golden の *.instance・*.process)
    ///   @test(the_outcome_is_written_in_the_width_of_the_structure) @test(sake::guests runas::the_default_host_matches_windows)
    ///
    /// # Errors
    /// 書けない構造体 (呼び出しのときは読めた)。
    pub fn write(self, guest: &mut Guest<'_>, info: ShellExecuteAt) -> Result<(), Halt> {
        let (instance, process, size) = match info.width() {
            Word::Narrow => (32, 56, 4),
            Word::Wide => (56, 104, 8),
        };
        for (offset, value) in [(instance, Some(self.instance())), (process, self.process())] {
            let Some(value) = value else { continue };
            let bytes = u64::from(value).to_le_bytes();
            let Some((field, _)) = bytes.split_at_checked(size) else { continue };
            refuse_fault(guest.write(info.at().wrapping_add(offset), field), Kernel32Case::UnwritableExecuteInfo)?;
        }
        Ok(())
    }
}
