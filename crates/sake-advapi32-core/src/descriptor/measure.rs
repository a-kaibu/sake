//! 記述子の長さと、正しさ (advapi32 の `GetSecurityDescriptorLength`・`IsValidSecurityDescriptor`)。

#[cfg(test)]
mod tests;

use sake_winapi::args::{Psd, Psid};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, OrFault as _, Va};
use sake_winapi::step::{Answer, Halt};
use sake_winapi::word::Word;

use super::calls::Described;
use super::{At, Head, Length, List, Principal, REVISION};
use crate::acl::memory::valid_acl;
use crate::sid::memory::{part_count, read_valid};
use crate::sid::size;

/// 番地 `acl` の一覧の頭に書いた大きさ。
fn list_room(guest: &mut Guest<'_>, acl: u32) -> Result<u32, Halt> {
    guest.read(Va::new(acl).wrapping_add(2)).map(|size| u32::from(u16::from_le_bytes(size)))
}

/// `GetSecurityDescriptorLength(記述子)`。
///
/// # 契約
/// - 拒む: 触れない番地は `Fault`。4 GiB より先を指す番地
/// - 後: 頭の大きさに、NULL でない所有者と組の SID の長さと、ある NULL でない一覧の頭の大きさ (4 の倍数に切り上げる) を足した値。版と中身は確かめず、
///   最後のエラーは変えない @test(a_descriptor_is_as_long_as_its_parts) @test(sake::guests acls::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むもの。
pub fn get_security_descriptor_length(mut described: Described<'_>, (at,): (Psd,)) -> Result<Answer, Halt> {
    let place = Va::new(at.0);
    // 制御の旗から読む。
    described.guest.read::<2>(place.wrapping_add(2))?;
    let head = described.head(place)?;
    let mut length = if described.word == Word::Wide && !head.relative() { Length::WIDE_HEAD } else { Length::HEAD };
    for sid in [Principal::Owner, Principal::Group].map(|principal| head.principal(At(at.0), principal)) {
        if sid != 0 {
            length = length.holding(size(part_count(&mut described.guest, Psid(sid))?));
        }
    }
    for list in [List::Sacl, List::Dacl].map(|list| head.list(At(at.0), list)) {
        if let Some(acl) = list.filter(|acl| *acl != 0) {
            length = length.holding(list_room(&mut described.guest, acl)?);
        }
    }
    Ok(Answer::new(length.0))
}

/// `IsValidSecurityDescriptor(記述子)`。
///
/// # 契約
/// - 拒む: 一覧の項目の中身による一覧
/// - 後: 版が 1 で、NULL でない所有者と組が正しい SID で、ある NULL でない一覧が正しければ TRUE (最後のエラーは変えない)。他は (NULL も読めない記述子も)
///   ERROR_INVALID_SECURITY_DESCR で FALSE @test(a_descriptor_is_valid_when_its_parts_are) @test(sake::guests acls::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むもの。
pub fn is_valid_security_descriptor(mut described: Described<'_>, (at,): (Psd,)) -> Result<Answer, Halt> {
    Ok(if holds(&mut described, at)? { Answer::new(1) } else { Answer::fail(WinError::INVALID_SECURITY_DESCR, 0) })
}

/// 記述子 `at` の頭。読めないか、番地が 4 GiB より先を指せば `None`。
fn peek(Described { guest, word }: &mut Described<'_>, at: Va) -> Result<Option<Head>, Halt> {
    let Ok(bytes) = guest.read(at).or_fault()? else { return Ok(None) };
    let head = Head::read(bytes);
    if *word == Word::Narrow || head.relative() {
        return Ok(Some(head));
    }
    let Ok(bytes) = guest.read(at).or_fault()? else { return Ok(None) };
    Ok(Head::read_wide(bytes))
}

/// 記述子 `at` の版・所有者・組・二つの一覧の全てが正しいか。
fn holds(described: &mut Described<'_>, at: Psd) -> Result<bool, Halt> {
    let Some(head) = peek(described, Va::new(at.0))?.filter(|head| head.revision == REVISION) else { return Ok(false) };
    for sid in [Principal::Owner, Principal::Group].map(|principal| head.principal(At(at.0), principal)) {
        if sid != 0 && read_valid(&mut described.guest, Psid(sid))?.is_none() {
            return Ok(false);
        }
    }
    for list in [List::Dacl, List::Sacl].map(|list| head.list(At(at.0), list)) {
        if let Some(acl) = list.filter(|acl| *acl != 0)
            && valid_acl(&mut described.guest, Va::new(acl))?.is_none()
        {
            return Ok(false);
        }
    }
    Ok(true)
}
