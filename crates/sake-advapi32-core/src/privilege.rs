//! 特権の名前と番号 (LUID)、トークンの持つ特権。

pub mod calls;

/// 番号 [`FIRST`] からの順の、特権の名前 (winnt.h の SE_*_NAME)。
pub const NAMES: [&str; 35] = [
    "SeCreateTokenPrivilege",
    "SeAssignPrimaryTokenPrivilege",
    "SeLockMemoryPrivilege",
    "SeIncreaseQuotaPrivilege",
    "SeMachineAccountPrivilege",
    "SeTcbPrivilege",
    "SeSecurityPrivilege",
    "SeTakeOwnershipPrivilege",
    "SeLoadDriverPrivilege",
    "SeSystemProfilePrivilege",
    "SeSystemtimePrivilege",
    "SeProfileSingleProcessPrivilege",
    "SeIncreaseBasePriorityPrivilege",
    "SeCreatePagefilePrivilege",
    "SeCreatePermanentPrivilege",
    "SeBackupPrivilege",
    "SeRestorePrivilege",
    "SeShutdownPrivilege",
    "SeDebugPrivilege",
    "SeAuditPrivilege",
    "SeSystemEnvironmentPrivilege",
    "SeChangeNotifyPrivilege",
    "SeRemoteShutdownPrivilege",
    "SeUndockPrivilege",
    "SeSyncAgentPrivilege",
    "SeEnableDelegationPrivilege",
    "SeManageVolumePrivilege",
    "SeImpersonatePrivilege",
    "SeCreateGlobalPrivilege",
    "SeTrustedCredManAccessPrivilege",
    "SeRelabelPrivilege",
    "SeIncreaseWorkingSetPrivilege",
    "SeTimeZonePrivilege",
    "SeCreateSymbolicLinkPrivilege",
    "SeDelegateSessionUserImpersonatePrivilege",
];

/// 始めの特権の番号 (SE_MIN_WELL_KNOWN_PRIVILEGE)。
const FIRST: u32 = 2;
/// 管理者に上げていない利用者のトークンが持つ特権 (SeShutdown・SeChangeNotify・SeUndock・SeIncreaseWorkingSet・SeTimeZone)。
const LIMITED: [u32; 5] = [19, 23, 25, 33, 34];
/// SeChangeNotifyPrivilege (全ての利用者が持つ)。
const CHANGE_NOTIFY: u32 = 23;

/// 名前 (UTF-16、大文字と小文字は同じ) の特権の番号。
///
/// # 契約
/// - 拒む: 特権の名前でなければ `None`
/// - 後: [`NAMES`] の位置に [`FIRST`] を足した番号 @test(sake-advapi32-core::privilege tests::every_name_has_its_number)
#[must_use]
pub fn number(name: &[u16]) -> Option<u32> {
    let at = NAMES.iter().position(|known| known.len() == name.len() && known.bytes().zip(name).all(|(known, &unit)| u8::try_from(unit).is_ok_and(|unit| unit.eq_ignore_ascii_case(&known))))?;
    u32::try_from(at).ok().map(|at| at.saturating_add(FIRST))
}

/// 番号 `number` の特権の名前。
///
/// # 契約
/// - 拒む: 特権の番号でなければ `None`
/// - 後: [`number`] の逆 @test(sake-advapi32-core::privilege tests::every_name_has_its_number)
#[must_use]
pub fn name(number: u32) -> Option<&'static str> {
    let at = usize::try_from(number.checked_sub(FIRST)?).ok()?;
    NAMES.get(at).copied()
}

/// 番号 `number` の特権をトークンが持つか (`elevated` は管理者に上げたプロセスか)。
///
/// # 契約
/// - 拒む: 管理者に上げたトークンの SeChangeNotify の他の特権は (測っていない) `None`
/// - 後: SeChangeNotify は持つ。上げていなければ [`LIMITED`] の番号だけ持つ @test(sake-advapi32-core::privilege tests::a_limited_token_holds_five)
#[must_use]
pub fn held(number: u32, elevated: bool) -> Option<bool> {
    if number == CHANGE_NOTIFY {
        return Some(true);
    }
    (!elevated).then(|| LIMITED.contains(&number))
}

/// SE_PRIVILEGE_ENABLED。
const ENABLED: u32 = 2;
/// SE_PRIVILEGE_REMOVED。
const REMOVED: u32 = 4;

/// AdjustTokenPrivileges に渡した一つの特権の変え方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Change {
    /// LUID の下の半分 (特権の番号)。
    pub low: u32,
    /// LUID の上の半分。
    pub high: u32,
    /// 属性。
    pub attributes: u32,
}

impl Change {
    /// LUID_AND_ATTRIBUTES の 12 バイトから。
    ///
    /// # 契約
    /// - 後: 欄ごとの値 @test(only_held_privileges_are_all_assigned)
    const fn read(&[a, b, c, d, e, f, g, h, i, j, k, l]: &[u8; 12]) -> Self {
        Self { low: u32::from_le_bytes([a, b, c, d]), high: u32::from_le_bytes([e, f, g, h]), attributes: u32::from_le_bytes([i, j, k, l]) }
    }
}

/// 変え方 `changes` を、上げたか `elevated` のトークンに当てたとき、全ての特権を持つか。
///
/// # 契約
/// - 拒む: 持つかを測っていない特権と、持つ特権を有効と無効の他に変えるもの (持たない特権は取り除きも受ける) は `None`
/// - 後: 全て持てば真
#[must_use]
pub fn adjusted(changes: &[Change], elevated: bool) -> Option<bool> {
    let mut all = true;
    for &Change { low, high, attributes } in changes {
        let present = high == 0 && held(low, elevated)?;
        // 持たない特権は、どの属性で変えても持たないまま。持つ特権は有効と無効だけを変えられる。
        if attributes != 0 && attributes != ENABLED && (attributes != REMOVED || present) {
            return None;
        }
        all &= present;
    }
    Some(all)
}
