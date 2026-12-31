//! 利用者と組の名前と SID (LookupAccountSid・LookupAccountName の答え)。
//!
//! 機械の名前は [`MACHINE_NAME`]、利用者は [`USER_NAME`]。決まった組の名前・領域・種類は Windows 実機の答え (guest/accounts.golden)。

pub mod calls;
pub mod text;
pub mod user;
#[cfg(test)]
mod tests;

/// 機械の名前 (kernel32 の GetComputerNameA と同じ)。
pub const MACHINE_NAME: &str = "SAKE";
/// 利用者の名前 (shell32 の特別なフォルダーと同じ)。
pub const USER_NAME: &str = "sake";
/// 機械の SID の、権限 5 の後の部分 (S-1-5-21-1935655697-854245398-1177238915)。Windows では入れるたびに違う。
pub const MACHINE_SID: [u32; 4] = [21, 1_935_655_697, 854_245_398, 1_177_238_915];

/// GetUserNameW が `room` 文字の入れ物へ書くバイト (終わりの 0 を含む名前の、入るところまで)。
///
/// # 契約
/// - 後: UTF-16 の名前と終わりの 0 の初めの `room` 単位
#[must_use]
pub fn user_name_wide(room: u32) -> Vec<u8> {
    let units = USER_NAME.bytes().chain([0]).flat_map(|byte| u16::from(byte).to_le_bytes());
    units.take(sake_num::host_len(room).saturating_mul(2)).collect()
}

/// SID_NAME_USE。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// 利用者。
    User,
    /// 組。
    Group,
    /// 領域。
    Domain,
    /// 別名の組。
    Alias,
    /// 決まった組。
    WellKnownGroup,
    /// 整合性の水準。
    Label,
}

impl Kind {
    /// SID_NAME_USE の値。
    #[must_use]
    pub const fn code(self) -> u32 {
        match self {
            Self::User => 1,
            Self::Group => 2,
            Self::Domain => 3,
            Self::Alias => 4,
            Self::WellKnownGroup => 5,
            Self::Label => 10,
        }
    }
}

/// 利用者か組か領域。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Account {
    /// SID の権限の最後のバイト (他の 5 バイトは 0)。
    authority: u8,
    /// SID の部分。
    parts: &'static [u32],
    /// SID から引いた名前 (機械の領域は空)。
    pub name: &'static str,
    /// 領域の名前 (無ければ空)。
    pub domain: &'static str,
    /// 種類。
    pub kind: Kind,
}

const fn entry(authority: u8, parts: &'static [u32], name: &'static str, domain: &'static str, kind: Kind) -> Account {
    Account { authority, parts, name, domain, kind }
}

const NT: &str = "NT AUTHORITY";
const BUILTIN: &str = "BUILTIN";
const LABEL: &str = "Mandatory Label";
const APPS: &str = "APPLICATION PACKAGE AUTHORITY";
const SERVICE: &str = "NT SERVICE";
const MACHINES: &str = "NT VIRTUAL MACHINE";
const WINDOW: &str = "Window Manager";

/// 機械の領域の下の SID の部分。
macro_rules! local {
    ($($rid:literal)?) => {{
        const PARTS: &[u32] = &[MACHINE_SID[0], MACHINE_SID[1], MACHINE_SID[2], MACHINE_SID[3] $(, $rid)?];
        PARTS
    }};
}

/// 知っている全て。
static ACCOUNTS: &[Account] = &[
    entry(0, &[0], "NULL SID", "", Kind::WellKnownGroup),
    entry(1, &[0], "Everyone", "", Kind::WellKnownGroup),
    entry(2, &[0], "LOCAL", "", Kind::WellKnownGroup),
    entry(2, &[1], "CONSOLE LOGON", "", Kind::WellKnownGroup),
    entry(3, &[0], "CREATOR OWNER", "", Kind::WellKnownGroup),
    entry(3, &[1], "CREATOR GROUP", "", Kind::WellKnownGroup),
    entry(3, &[2], "CREATOR OWNER SERVER", "", Kind::WellKnownGroup),
    entry(3, &[3], "CREATOR GROUP SERVER", "", Kind::WellKnownGroup),
    entry(3, &[4], "OWNER RIGHTS", "", Kind::WellKnownGroup),
    entry(5, &[], "NT Pseudo Domain", "NT Pseudo Domain", Kind::Domain),
    entry(5, &[1], "DIALUP", NT, Kind::WellKnownGroup),
    entry(5, &[2], "NETWORK", NT, Kind::WellKnownGroup),
    entry(5, &[3], "BATCH", NT, Kind::WellKnownGroup),
    entry(5, &[4], "INTERACTIVE", NT, Kind::WellKnownGroup),
    entry(5, &[6], "SERVICE", NT, Kind::WellKnownGroup),
    entry(5, &[7], "ANONYMOUS LOGON", NT, Kind::WellKnownGroup),
    entry(5, &[8], "PROXY", NT, Kind::WellKnownGroup),
    entry(5, &[9], "ENTERPRISE DOMAIN CONTROLLERS", NT, Kind::WellKnownGroup),
    entry(5, &[10], "SELF", NT, Kind::WellKnownGroup),
    entry(5, &[11], "Authenticated Users", NT, Kind::WellKnownGroup),
    entry(5, &[12], "RESTRICTED", NT, Kind::WellKnownGroup),
    entry(5, &[13], "TERMINAL SERVER USER", NT, Kind::WellKnownGroup),
    entry(5, &[14], "REMOTE INTERACTIVE LOGON", NT, Kind::WellKnownGroup),
    entry(5, &[15], "This Organization", NT, Kind::WellKnownGroup),
    entry(5, &[17], "IUSR", NT, Kind::WellKnownGroup),
    entry(5, &[18], "SYSTEM", NT, Kind::WellKnownGroup),
    entry(5, &[19], "LOCAL SERVICE", NT, Kind::WellKnownGroup),
    entry(5, &[20], "NETWORK SERVICE", NT, Kind::WellKnownGroup),
    entry(5, &[22], "ENTERPRISE READ-ONLY DOMAIN CONTROLLERS BETA", NT, Kind::WellKnownGroup),
    entry(5, &[32], "BUILTIN", BUILTIN, Kind::Domain),
    entry(5, &[32, 544], "Administrators", BUILTIN, Kind::Alias),
    entry(5, &[32, 545], "Users", BUILTIN, Kind::Alias),
    entry(5, &[32, 546], "Guests", BUILTIN, Kind::Alias),
    entry(5, &[32, 547], "Power Users", BUILTIN, Kind::Alias),
    entry(5, &[32, 550], "Print Operators", BUILTIN, Kind::Alias),
    entry(5, &[32, 551], "Backup Operators", BUILTIN, Kind::Alias),
    entry(5, &[32, 552], "Replicator", BUILTIN, Kind::Alias),
    entry(5, &[32, 555], "Remote Desktop Users", BUILTIN, Kind::Alias),
    entry(5, &[32, 556], "Network Configuration Operators", BUILTIN, Kind::Alias),
    entry(5, &[32, 558], "Performance Monitor Users", BUILTIN, Kind::Alias),
    entry(5, &[32, 559], "Performance Log Users", BUILTIN, Kind::Alias),
    entry(5, &[32, 562], "Distributed COM Users", BUILTIN, Kind::Alias),
    entry(5, &[32, 568], "IIS_IUSRS", BUILTIN, Kind::Alias),
    entry(5, &[32, 569], "Cryptographic Operators", BUILTIN, Kind::Alias),
    entry(5, &[32, 573], "Event Log Readers", BUILTIN, Kind::Alias),
    entry(5, &[32, 574], "Certificate Service DCOM Access", BUILTIN, Kind::Alias),
    entry(5, &[32, 575], "RDS Remote Access Servers", BUILTIN, Kind::Alias),
    entry(5, &[32, 576], "RDS Endpoint Servers", BUILTIN, Kind::Alias),
    entry(5, &[32, 577], "RDS Management Servers", BUILTIN, Kind::Alias),
    entry(5, &[32, 578], "Hyper-V Administrators", BUILTIN, Kind::Alias),
    entry(5, &[32, 579], "Access Control Assistance Operators", BUILTIN, Kind::Alias),
    entry(5, &[32, 580], "Remote Management Users", BUILTIN, Kind::Alias),
    entry(5, &[32, 581], "System Managed Accounts Group", BUILTIN, Kind::Alias),
    entry(5, &[32, 582], "Storage Replica Administrators", BUILTIN, Kind::Alias),
    entry(5, &[32, 583], "Device Owners", BUILTIN, Kind::Alias),
    entry(5, &[32, 584], "User Mode Hardware Operators", BUILTIN, Kind::Alias),
    entry(5, &[32, 585], "OpenSSH Users", BUILTIN, Kind::Alias),
    entry(5, &[33], "WRITE RESTRICTED", NT, Kind::WellKnownGroup),
    entry(5, &[64, 10], "NTLM Authentication", NT, Kind::WellKnownGroup),
    entry(5, &[64, 14], "SChannel Authentication", NT, Kind::WellKnownGroup),
    entry(5, &[64, 21], "Digest Authentication", NT, Kind::WellKnownGroup),
    entry(5, &[80], "NT SERVICE", SERVICE, Kind::Domain),
    entry(5, &[80, 0], "ALL SERVICES", SERVICE, Kind::WellKnownGroup),
    entry(5, &[83], "NT VIRTUAL MACHINE", MACHINES, Kind::Domain),
    entry(5, &[83, 0], "Virtual Machines", MACHINES, Kind::WellKnownGroup),
    entry(5, &[90], "Window Manager", WINDOW, Kind::Domain),
    entry(5, &[90, 0], "Window Manager Group", WINDOW, Kind::WellKnownGroup),
    entry(5, &[113], "Local account", NT, Kind::WellKnownGroup),
    entry(5, &[114], "Local account and member of Administrators group", NT, Kind::WellKnownGroup),
    entry(5, &[1000], "Other Organization", NT, Kind::WellKnownGroup),
    entry(15, &[2, 1], "ALL APPLICATION PACKAGES", APPS, Kind::WellKnownGroup),
    entry(15, &[2, 2], "ALL RESTRICTED APPLICATION PACKAGES", APPS, Kind::WellKnownGroup),
    entry(15, &[3, 1], "Your Internet connection", APPS, Kind::WellKnownGroup),
    entry(15, &[3, 2], "Your Internet connection, including incoming connections from the Internet", APPS, Kind::WellKnownGroup),
    entry(16, &[], "Mandatory Label", LABEL, Kind::Domain),
    entry(16, &[0], "Untrusted Mandatory Level", LABEL, Kind::Label),
    entry(16, &[4096], "Low Mandatory Level", LABEL, Kind::Label),
    entry(16, &[8192], "Medium Mandatory Level", LABEL, Kind::Label),
    entry(16, &[8448], "Medium Plus Mandatory Level", LABEL, Kind::Label),
    entry(16, &[12288], "High Mandatory Level", LABEL, Kind::Label),
    entry(16, &[16384], "System Mandatory Level", LABEL, Kind::Label),
    entry(16, &[20480], "Protected Process Mandatory Level", LABEL, Kind::Label),
    entry(18, &[1], "Authentication authority asserted identity", "", Kind::WellKnownGroup),
    entry(18, &[2], "Service asserted identity", "", Kind::WellKnownGroup),
    entry(5, local!(), "", MACHINE_NAME, Kind::Domain),
    entry(5, local!(500), "Administrator", MACHINE_NAME, Kind::User),
    entry(5, local!(501), "Guest", MACHINE_NAME, Kind::User),
    entry(5, local!(503), "DefaultAccount", MACHINE_NAME, Kind::User),
    entry(5, local!(504), "WDAGUtilityAccount", MACHINE_NAME, Kind::User),
    entry(5, local!(513), "None", MACHINE_NAME, Kind::Group),
    entry(5, local!(1001), USER_NAME, MACHINE_NAME, Kind::User),
];

/// `領域\\` の形 (名前が空) で引けるもの。NT SERVICE・NT VIRTUAL MACHINE・Window Manager は領域なのに決まった組の種類で答える。
static TRAILING: [Account; 5] = [
    entry(5, &[32], BUILTIN, BUILTIN, Kind::Domain),
    entry(5, local!(), "", MACHINE_NAME, Kind::Domain),
    entry(5, &[80], SERVICE, SERVICE, Kind::WellKnownGroup),
    entry(5, &[83], MACHINES, MACHINES, Kind::WellKnownGroup),
    entry(5, &[90], WINDOW, WINDOW, Kind::WellKnownGroup),
];

/// SID の版。
const REVISION: u8 = 1;

impl Account {
    /// SID のバイト。
    #[must_use]
    pub fn sid(&self) -> Vec<u8> {
        // 表の部分は 5 個まで。
        let count = self.parts.iter().fold(0u8, |count, _| count.saturating_add(1));
        [REVISION, count, 0, 0, 0, 0, 0, self.authority].into_iter().chain(self.parts.iter().flat_map(|part| part.to_le_bytes())).collect()
    }

    /// SID のバイト `sid` の持ち主。版の下の 4 ビットと部分の数を確かめた SID を渡す。
    #[must_use]
    pub fn by_sid(sid: &[u8]) -> Option<&'static Self> {
        let (head, parts) = sid.split_first_chunk::<8>()?;
        let [_, _, 0, 0, 0, 0, 0, authority] = *head else { return None };
        ACCOUNTS.iter().find(|account| account.authority == authority && account.parts.iter().flat_map(|part| part.to_le_bytes()).eq(parts.iter().copied()))
    }

    /// 名前 `name` (`領域\名前` の形も。ASCII の大文字と小文字は同じ) の持ち主。
    #[must_use]
    pub fn by_name(name: &str) -> Option<&'static Self> {
        if name.is_empty() || name == "\\" {
            return Self::bare(BUILTIN);
        }
        match name.split_once('\\') {
            None => Self::bare(name),
            Some(("", rest)) => Self::bare(rest),
            Some((domain, "")) => TRAILING.iter().find(|account| same(account.domain, domain)),
            // 領域そのものに領域を付けて引けるのは Mandatory Label だけ。
            Some((domain, rest)) => Self::preferred(rest, |account| {
                (account.kind != Kind::Domain || account.domain == LABEL) && (same(account.domain, domain) || (account.domain.is_empty() && same(domain, NT)))
            }),
        }
    }

    /// 領域を付けない名前の持ち主。
    fn bare(name: &str) -> Option<&'static Self> {
        Self::preferred(name, |account| !account.needs_domain())
    }

    /// `wanted` に当てはまって名前 `name` で引けるもの。機械と利用者の名前は大文字と小文字だけが違うので、綴りの同じものを
    /// 先に選ぶ。
    fn preferred(name: &str, wanted: impl Fn(&Self) -> bool) -> Option<&'static Self> {
        let mut first = None;
        for account in ACCOUNTS {
            if wanted(account) && account.called(name) {
                if account.forward() == name {
                    return Some(account);
                }
                first = first.or(Some(account));
            }
        }
        first
    }

    /// 名前から引くときの名前 (領域は領域の名前)。
    const fn forward(&self) -> &'static str {
        match self.kind {
            Kind::Domain => self.domain,
            Kind::User | Kind::Group | Kind::Alias | Kind::WellKnownGroup | Kind::Label => self.name,
        }
    }

    /// `name` で引けるか (別の名前も)。
    fn called(&self, name: &str) -> bool {
        same(self.forward(), name) || (self.domain == NT && ((self.name == "LOCAL SERVICE" && same(name, "LocalService")) || (self.name == "NETWORK SERVICE" && same(name, "NetworkService"))))
    }

    /// 領域を付けないと引けないか。
    fn needs_domain(&self) -> bool {
        self.kind != Kind::Domain && [SERVICE, MACHINES, WINDOW].contains(&self.domain)
    }
}

const fn same(one: &str, two: &str) -> bool {
    one.eq_ignore_ascii_case(two)
}
