//! 特権の番号と変更 (advapi32 の `LookupPrivilegeValueA`・`W`・`AdjustTokenPrivileges`)。
//!
//! 有効にした特権は、問う関数 (GetTokenInformation の TokenPrivileges と AdjustTokenPrivileges の前の状態) を扱わないので、覚えない。

#[cfg(test)]
mod tests;

use sake_kernel32_core::handles::{Handles, Object};
use sake_num::{Absent, OrAbsent as _};
use sake_winapi::args::{Capacity, Flags, Handle};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt, refuse_fault};

use super::{Change, NAMES, adjusted, number};
use crate::cases::Advapi32Case;

/// ERROR_NOT_ALL_ASSIGNED
const NOT_ALL_ASSIGNED: WinError = WinError::code::<1300>();
/// ERROR_NO_SUCH_PRIVILEGE
const NO_SUCH_PRIVILEGE: WinError = WinError::code::<1313>();
/// 名前の長さの上限 (これより長い特権の名前は無い)。
const MOST_NAME: usize = 64;

/// 理由 `case` で止まる。
fn refused(case: Advapi32Case) -> Halt {
    Halt::Refused(case.into())
}

/// 名前 `name` の特権の番号を `luid` に書く。
///
/// # 契約
/// - 拒む: 書けない受け取り先
/// - 後: 特権の名前は番号 (上の半分は 0) を書いて TRUE で最後のエラーは 0、他は 0 の番号を書いて FALSE と ERROR_NO_SUCH_PRIVILEGE
///   @test(a_name_and_its_number_go_together) @test(sake::guests privilege::the_default_host_matches_windows)
fn lookup(guest: &mut Guest<'_>, name: &[u16], luid: Va) -> Result<Answer, Halt> {
    let found = number(name);
    refuse_fault(guest.write_words(luid, &[found.absent(Absent::Windows("privilege"), 0), 0]), Advapi32Case::UnwritableReceiver)?;
    Ok(if found.is_some() { Answer::fail(WinError::SUCCESS, 1) } else { Answer::fail(NO_SUCH_PRIVILEGE, 0) })
}

/// `LookupPrivilegeValueA(機械, 名前, 受け取り先)`。
///
/// # 契約
/// - 拒む: 別の機械の名前、読めない名前、書けない受け取り先
/// - 後: [`lookup`] の答え @test(a_name_and_its_number_go_together) @test(sake::guests x64shell::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むもの。
pub fn lookup_privilege_value_a(mut guest: Guest<'_>, (system, name, luid): (Va, Va, Va)) -> Result<Answer, Halt> {
    if system.get() != 0 {
        return Err(refused(Advapi32Case::OtherSystem));
    }
    let bytes = refuse_fault(guest.c_string(name, MOST_NAME), Advapi32Case::UnreadableName)?;
    // MOST_NAME より長い名前はどの特権でもないので、空の名前と同じく無いと答える。
    let units: Vec<u16> = bytes.absent_default(Absent::OutOfRange).into_iter().map(u16::from).collect();
    lookup(&mut guest, &units, luid)
}

/// `LookupPrivilegeValueW(機械, 名前, 受け取り先)`。
///
/// # 契約
/// - 拒む: 別の機械の名前、読めない名前、書けない受け取り先
/// - 後: [`lookup`] の答え @test(a_name_and_its_number_go_together) @test(sake::guests x64shell::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むもの。
pub fn lookup_privilege_value_w(mut guest: Guest<'_>, (system, name, luid): (Va, Va, Va)) -> Result<Answer, Halt> {
    if system.get() != 0 {
        return Err(refused(Advapi32Case::OtherSystem));
    }
    let units = refuse_fault(guest.wide_string(name, MOST_NAME), Advapi32Case::UnreadableName)?;
    lookup(&mut guest, &units.absent_default(Absent::OutOfRange), luid)
}

/// 特権を変える関数の借りるもの。
pub struct Adjusting<'a> {
    /// 呼んだプログラムのメモリ。
    pub guest: Guest<'a>,
    /// ハンドルの表。
    pub handles: &'a Handles,
    /// 管理者に上げたプロセスか。
    pub elevated: bool,
}

/// `AdjustTokenPrivileges(トークン, 全て無効にするか, 新しい状態, 大きさ, 前の状態, 前の大きさ)`。
///
/// # 契約
/// - 拒む: 全て無効にする・前の状態を問う・新しい状態が NULL・有効と無効の他の属性・持つかを測っていない特権・読めない状態
/// - 後: 開いていないハンドルは FALSE と ERROR_INVALID_HANDLE、TOKEN_ADJUST_PRIVILEGES の無いトークンは FALSE と ERROR_ACCESS_DENIED。他は TRUE で、
///   全ての特権を持てば最後のエラーは 0、持たない特権があれば ERROR_NOT_ALL_ASSIGNED @test(only_held_privileges_are_all_assigned) @test(sake::guests x64shell::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むもの。
pub fn adjust_token_privileges(
    Adjusting { mut guest, handles, elevated }: Adjusting<'_>,
    (token, disable_all, new_state, _length, previous, _needed): (Handle, Flags, Va, Capacity, Va, Va),
) -> Result<Answer, Halt> {
    let rights = match handles.get(token) {
        Some(Object::Token(rights, _)) => rights,
        Some(_) => return Err(refused(Advapi32Case::NotToken)),
        None => return Ok(Answer::fail(WinError::INVALID_HANDLE, 0)),
    };
    if !rights.adjust_privileges() {
        return Ok(Answer::fail(WinError::ACCESS_DENIED, 0));
    }
    if disable_all.0 != 0 || new_state.get() == 0 || previous.get() != 0 {
        return Err(refused(Advapi32Case::OtherPrivilegeAdjustment));
    }
    let [count] = refuse_fault(guest.words(new_state), Advapi32Case::OtherPrivilegeAdjustment)?;
    let count = usize::try_from(count).ok().filter(|&count| count <= NAMES.len()).ok_or_else(|| refused(Advapi32Case::OtherPrivilegeAdjustment))?;
    let bytes = refuse_fault(guest.read_vec(new_state.wrapping_add(4), count.saturating_mul(12)), Advapi32Case::OtherPrivilegeAdjustment)?;
    let changes: Vec<Change> = bytes.as_chunks::<12>().0.iter().map(Change::read).collect();
    let all = adjusted(&changes, elevated).ok_or_else(|| refused(Advapi32Case::OtherPrivilegeAdjustment))?;
    Ok(Answer::fail(if all { WinError::SUCCESS } else { NOT_ALL_ASSIGNED }, 1))
}
