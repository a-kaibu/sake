//! 一覧の関数 (advapi32 の `InitializeAcl`・`IsValidAcl`・`AddAccessAllowedAce`・`AddAce`・`GetAce`・`GetAclInformation` など)。
//!
//! 呼び出し元のメモリだけを触る。確かめる順と、種類ごとの SID の場所は Windows 実機 (guest/acls.golden・guest/aclforms.golden) の
//! とおり。

#[cfg(test)]
mod tests;

use sake_core::end::Broken;
use sake_num::len32;
use sake_winapi::args::{AccessMask, Capacity, Flags, Index, InfoClass, Psid, Revision};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::portable::WordOut;
use sake_winapi::step::{Answer, Halt};

use super::memory::{listed, touch_acl, valid_acl};
use super::{ALLOWED, Base, DENIED, Insertion, NEWEST, Plain, Refusal, Wanted, ace_offset, information, insert};
use crate::cases::Advapi32Case;
use crate::sid::memory::read_valid;

/// 最後のエラーを `error` にして FALSE。
const fn failed(error: WinError) -> Result<Answer, Halt> {
    Ok(Answer::fail(error, 0))
}

/// `InitializeAcl(一覧, 大きさ, 版)`。
///
/// # 契約
/// - 拒む: 触れない番地は `Fault`
/// - 後: 大きさが 8 より小さければ ERROR_INSUFFICIENT_BUFFER、版が 2〜4 でないか大きさが 0xFFFC を超えれば ERROR_INVALID_PARAMETER で FALSE。
///   他は版・4 の倍数に切り下げた大きさ・項目 0 の頭だけを書いて TRUE (最後のエラーは変えない) @test(entries_are_added_in_order) @test(sake::guests acls::the_default_host_matches_windows) @test(sake::guests aclforms::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むもの。
pub fn initialize_acl(mut guest: Guest<'_>, (acl, size, revision): (Va, Capacity, Revision)) -> Result<Answer, Halt> {
    let head = match (Wanted { size: size.0, revision: revision.0 }).head() {
        Ok(head) => head,
        Err(Refusal::TooSmall) => return failed(WinError::INSUFFICIENT_BUFFER),
        Err(Refusal::OutOfRange) => return failed(WinError::INVALID_PARAMETER),
    };
    let [_, _, low, high, ..] = head;
    // 大きさから書く。
    guest.write(acl.wrapping_add(2), &[low, high])?;
    guest.write(acl, &head)?;
    Ok(Answer::new(1))
}

/// `IsValidAcl(一覧)`。
///
/// # 契約
/// - 拒む: SID の後の中身による項目のある一覧
/// - 後: [`valid_acl`] なら TRUE (最後のエラーは変えない)。他は ERROR_INVALID_ACL で FALSE @test(entries_are_added_in_order) @test(sake::guests acls::the_default_host_matches_windows) @test(sake::guests aclforms::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むもの。
pub fn is_valid_acl(mut guest: Guest<'_>, (acl,): (Va,)) -> Result<Answer, Halt> {
    match valid_acl(&mut guest, acl)? {
        Some(_) => Ok(Answer::new(1)),
        None => failed(WinError::INVALID_ACL),
    }
}

/// 一覧 `acl` の最後に、SID `sid` の項目 `plain` を足す。
///
/// # 契約
/// - 拒む: SID の後の中身による項目のある一覧。触れない番地は `Fault`
/// - 後: 確かめる順に、正しくない SID は ERROR_INVALID_SID、今の版か渡した版が 4 を超えれば ERROR_REVISION_MISMATCH、知らない旗は ERROR_INVALID_FLAGS、
///   正しくない一覧は ERROR_INVALID_ACL、入る所が無ければ ERROR_ALLOTTED_SPACE_EXCEEDED で FALSE。足せば、一覧の版は今の版と渡した版の大きい方になり
///   TRUE (最後のエラーは変えない) @test(entries_are_added_in_order) @test(sake::guests acls::the_default_host_matches_windows) @test(sake::guests aclforms::the_default_host_matches_windows)
fn add_plain(guest: &mut Guest<'_>, acl: Va, revision: Revision, sid: Psid, plain: Plain) -> Result<Answer, Halt> {
    let Some(sid) = read_valid(guest, sid)? else { return failed(WinError::INVALID_SID) };
    let [now] = guest.read(acl)?;
    let Some(revision) = u8::try_from(revision.0).ok().filter(|revision| now.max(*revision) <= NEWEST) else { return failed(WinError::REVISION_MISMATCH) };
    let Some(flags) = plain.flag_byte() else { return failed(WinError::INVALID_FLAGS) };
    let Some(bytes) = valid_acl(guest, acl)? else { return failed(WinError::INVALID_ACL) };
    let ace = plain.ace(flags, &sid).ok_or(Halt::Broken(Broken::State("読んだ SID の部分の数")))?;
    let Some(grown) = insert(&bytes, Insertion { index: usize::MAX, list: &ace, added: 1, revision }) else { return failed(WinError::ALLOTTED_SPACE_EXCEEDED) };
    guest.write(acl, &grown)?;
    Ok(Answer::new(1))
}

/// `AddAccessAllowedAce(一覧, 版, 権利, SID)`。
///
/// # 契約
/// - 拒む: [`add_plain`] と同じ
/// - 後: [`add_plain`] で許可の項目を旗 0 で足す @test(entries_are_added_in_order) @test(sake::guests acls::the_default_host_matches_windows) @test(sake::guests aclforms::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むもの。
pub fn add_access_allowed_ace(mut guest: Guest<'_>, (acl, revision, mask, sid): (Va, Revision, AccessMask, Psid)) -> Result<Answer, Halt> {
    add_plain(&mut guest, acl, revision, sid, Plain { kind: ALLOWED, flags: 0, mask: mask.0 })
}

/// `AddAccessAllowedAceEx(一覧, 版, 旗, 権利, SID)`。
///
/// # 契約
/// - 拒む: [`add_plain`] と同じ
/// - 後: [`add_plain`] で許可の項目を足す @test(entries_are_added_in_order) @test(sake::guests acls::the_default_host_matches_windows) @test(sake::guests aclforms::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むもの。
pub fn add_access_allowed_ace_ex(mut guest: Guest<'_>, (acl, revision, flags, mask, sid): (Va, Revision, Flags, AccessMask, Psid)) -> Result<Answer, Halt> {
    add_plain(&mut guest, acl, revision, sid, Plain { kind: ALLOWED, flags: flags.0, mask: mask.0 })
}

/// `AddAccessDeniedAce(一覧, 版, 権利, SID)`。
///
/// # 契約
/// - 拒む: [`add_plain`] と同じ
/// - 後: [`add_plain`] で拒みの項目を旗 0 で足す @test(entries_are_added_in_order) @test(sake::guests acls::the_default_host_matches_windows) @test(sake::guests aclforms::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むもの。
pub fn add_access_denied_ace(mut guest: Guest<'_>, (acl, revision, mask, sid): (Va, Revision, AccessMask, Psid)) -> Result<Answer, Halt> {
    add_plain(&mut guest, acl, revision, sid, Plain { kind: DENIED, flags: 0, mask: mask.0 })
}

/// `AddAccessDeniedAceEx(一覧, 版, 旗, 権利, SID)`。
///
/// # 契約
/// - 拒む: [`add_plain`] と同じ
/// - 後: [`add_plain`] で拒みの項目を足す @test(entries_are_added_in_order) @test(sake::guests acls::the_default_host_matches_windows) @test(sake::guests aclforms::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むもの。
pub fn add_access_denied_ace_ex(mut guest: Guest<'_>, (acl, revision, flags, mask, sid): (Va, Revision, Flags, AccessMask, Psid)) -> Result<Answer, Halt> {
    add_plain(&mut guest, acl, revision, sid, Plain { kind: DENIED, flags: flags.0, mask: mask.0 })
}

/// `AddAce(一覧, 版, 番号, 項目の並び, 並びの大きさ)`。
///
/// # 契約
/// - 拒む: 大きさ 0 の項目のある並び、255 を超える版、SID の後の中身による項目のある一覧。触れない番地は `Fault`
/// - 後: 正しくない一覧と、途中で終わる並びと、渡した版に合わない種類のある並びは ERROR_INVALID_PARAMETER、入る所が無ければ
///   ERROR_INSUFFICIENT_BUFFER で FALSE。他は番号 `index` の項目の前 (項目の数を超えれば最後) に入れ、一覧の版は今の版と渡した版の大きい方になり
///   TRUE (最後のエラーは変えない)。並びの項目の SID は見ない @test(a_run_of_entries_is_put_at_its_place) @test(sake::guests acls::the_default_host_matches_windows) @test(sake::guests aclforms::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むもの。
pub fn add_ace(mut guest: Guest<'_>, (acl, revision, index, list, size): (Va, Revision, Index, Va, Capacity)) -> Result<Answer, Halt> {
    let Some(bytes) = valid_acl(&mut guest, acl)? else { return failed(WinError::INVALID_PARAMETER) };
    let revision = u8::try_from(revision.0).map_err(|_| Halt::Refused(Advapi32Case::AclRevisionOver255.into()))?;
    let Some(added) = listed(&mut guest, list, size.0, revision)? else { return failed(WinError::INVALID_PARAMETER) };
    // 一覧より長い並びは入らないので、読まない。
    let Some(size) = usize::try_from(size.0).ok().filter(|size| *size <= bytes.len()) else { return failed(WinError::INSUFFICIENT_BUFFER) };
    let list = guest.read_vec(list, size)?;
    // usize に入らない番号は、末尾より後ろ。
    let index = match usize::try_from(index.0) {
        Ok(index) => index,
        Err(std::num::TryFromIntError { .. }) => usize::MAX,
    };
    let Some(grown) = insert(&bytes, Insertion { index, list: &list, added, revision }) else { return failed(WinError::INSUFFICIENT_BUFFER) };
    guest.write(acl, &grown)?;
    Ok(Answer::new(1))
}

/// `GetAce(一覧, 番号, 項目の番地の出力先)`。
///
/// # 契約
/// - 拒む: 触れない番地は `Fault`
/// - 後: 版が 2〜4 でない一覧と、項目の数以上の番号と、一覧からはみ出す項目は ERROR_INVALID_PARAMETER で FALSE (何も書かない)。他は項目の番地を書いて
///   TRUE (最後のエラーは変えない) @test(entries_are_added_in_order) @test(sake::guests acls::the_default_host_matches_windows) @test(sake::guests aclforms::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むもの。
pub fn get_ace(mut guest: Guest<'_>, (acl, index, out): (Va, Index, WordOut)) -> Result<Answer, Halt> {
    let bytes = touch_acl(&mut guest, acl)?;
    let place = usize::try_from(index.0).ok().and_then(|index| ace_offset(&bytes, index)).and_then(len32);
    let Some(place) = place else { return failed(WinError::INVALID_PARAMETER) };
    guest.write(out.at(), &out.encoded(Base(acl.get()).at(place)))?;
    Ok(Answer::new(1))
}

/// `GetAclInformation(一覧, 答えの出力先, 大きさ, 種類)`。
///
/// # 契約
/// - 拒む: 触れない番地は `Fault`
/// - 後: 版が 2〜4 でない一覧と、1・2 でない種類は ERROR_INVALID_PARAMETER、入れ物の大きさが足りなければ ERROR_INSUFFICIENT_BUFFER で FALSE (何も
///   書かない)。他は [`information`] を書いて TRUE (最後のエラーは変えない) @test(entries_are_added_in_order) @test(sake::guests acls::the_default_host_matches_windows) @test(sake::guests aclforms::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むもの。
pub fn get_acl_information(mut guest: Guest<'_>, (acl, out, size, kind): (Va, Va, Capacity, InfoClass)) -> Result<Answer, Halt> {
    let bytes = touch_acl(&mut guest, acl)?;
    let Some(told) = information(&bytes, kind.0) else { return failed(WinError::INVALID_PARAMETER) };
    if usize::try_from(size.0).is_ok_and(|size| size < told.len()) {
        return failed(WinError::INSUFFICIENT_BUFFER);
    }
    guest.write(out, &told)?;
    Ok(Answer::new(1))
}
