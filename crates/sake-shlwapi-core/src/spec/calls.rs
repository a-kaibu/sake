//! 名前とパターンの照合 (PathMatchSpecW)。規則は Windows 実機 (guest/x64shell.golden の match) で測った。

use sake_kernel32_core::ctype::upper;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt, refuse_fault};

use super::matches;
use crate::cases::ShlwapiCase;

#[cfg(test)]
mod tests;

/// 大文字に揃えた、終わりの 0 の前までの文字列。
fn folded(guest: &mut Guest<'_>, at: Va) -> Result<Vec<u16>, Halt> {
    if at.get() == 0 {
        return Err(Halt::Refused(ShlwapiCase::UnmeasuredNullPath.into()));
    }
    let units = refuse_fault(guest.wide_string(at, usize::MAX), ShlwapiCase::UnreadablePath)?;
    let units = units.ok_or(Halt::Refused(ShlwapiCase::UnreadablePath.into()))?;
    Ok(units.into_iter().map(upper).collect())
}

/// `PathMatchSpecW(名前, パターンの列)`。
///
/// # 契約
/// - 拒む: NULL と読めない文字列は `Refused`
/// - 後: [`matches`] なら TRUE、他は FALSE。最後のエラーは変えない @test(sake-shlwapi-core::spec::calls tests::case_is_folded_before_matching) @test(sake::guests x64shell::the_default_host_matches_windows)
pub fn path_match_spec_w(mut guest: Guest<'_>, (name, spec): (Va, Va)) -> Result<Answer, Halt> {
    let name = folded(&mut guest, name)?;
    let spec = folded(&mut guest, spec)?;
    Ok(Answer::new(u32::from(matches(&name, &spec))))
}
