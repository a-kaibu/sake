//! トークンにとっての SID (sake のトークンがどの組に入るか)。

use crate::account::{Account, MACHINE_SID, USER_NAME};

/// トークンにとっての SID。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Member {
    /// 入っていない。
    No,
    /// 拒むためだけの組 (上げていないトークンの Administrators)。
    DenyOnly,
    /// 利用者か、有効な組。
    Yes,
}

/// SID のバイト `sid` が sake のトークンに入るか (`elevated` は管理者に上げたプロセスか)。
///
/// # 契約
/// - 拒む: 測っていない SID は `None`
/// - 後: 利用者と、Everyone・LOCAL・CONSOLE LOGON・INTERACTIVE・Authenticated Users・This Organization・Users・
///   Local account・NTLM Authentication は [`Member::Yes`]。Administrators と「Administrators の組のローカル アカウント」は
///   上げていれば `Yes`、他は [`Member::DenyOnly`]。測って入らなかった組と、他の利用者の SID は [`Member::No`]
///   @kani(access_members) @test(sake::guests accesscheck::the_default_host_matches_windows)
#[must_use]
pub fn member(sid: &[u8], elevated: bool) -> Option<Member> {
    if Account::by_sid(sid).is_some_and(|account| account.name == USER_NAME) {
        return Some(Member::Yes);
    }
    let (head, parts) = sid.split_first_chunk::<8>()?;
    let [1, count, 0, 0, 0, 0, 0, authority] = *head else { return None };
    let (parts, []) = parts.as_chunks::<4>() else { return None };
    if usize::from(count) != parts.len() {
        return None;
    }
    let parts: Vec<u32> = parts.iter().map(|part| u32::from_le_bytes(*part)).collect();
    let administrators = if elevated { Member::Yes } else { Member::DenyOnly };
    match (authority, parts.as_slice()) {
        (1, [0]) | (2, [0 | 1]) | (5, [4 | 11 | 15 | 113] | [32, 545] | [64, 10]) => Some(Member::Yes),
        (5, [32, 544] | [114]) => Some(administrators),
        (5, &[21, a, b, c, rid]) => other_account([a, b, c, rid]),
        (0 | 3, [0]) | (5, [2 | 3 | 6 | 7 | 12 | 14 | 18] | [32, 547] | [21, ..]) | (16, [0x2000]) => Some(Member::No),
        _ => None,
    }
}

/// S-1-5-21 の後が `rest` (機械か領域の 3 つと RID) の SID (この機械の利用者でないもの)。
///
/// # 契約
/// - 拒む: この機械の「None」の組 (RID 513) は `None` (利用者が入る組で、記述子では測っていない)
/// - 後: 他は [`Member::No`] @kani(access_members)
pub(super) const fn other_account([a, b, c, rid]: [u32; 4]) -> Option<Member> {
    let [_, x, y, z] = MACHINE_SID;
    if a == x && b == y && c == z && rid == 513 { None } else { Some(Member::No) }
}
