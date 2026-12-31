//! アクセスの判定 (AccessCheck・MapGenericMask・AreAllAccessesGranted・AreAnyAccessesGranted) の決まり (guest/accesscheck.golden)。
//! ゲストのメモリとハンドルの表は [`calls`] が扱う。

pub mod calls;
mod member;
#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

pub use self::member::{Member, member};

use crate::acl;

/// GENERIC_READ・WRITE・EXECUTE・ALL。
const GENERIC: [u32; 4] = [0x8000_0000, 0x4000_0000, 0x2000_0000, 0x1000_0000];
/// ACCESS_SYSTEM_SECURITY。
const SYSTEM_SECURITY: u32 = 0x0100_0000;
/// MAXIMUM_ALLOWED。
const MAXIMUM_ALLOWED: u32 = 0x0200_0000;
/// 物の権利 (下の 16 ビット) と標準の権利 (DELETE から SYNCHRONIZE)。
const OBJECT: u32 = 0x001F_FFFF;
/// 所有者がいつも持つ権利 (READ_CONTROL と WRITE_DAC)。
const OWNER: u32 = 0x0006_0000;
/// INHERIT_ONLY_ACE。
const INHERIT_ONLY: u8 = 0x08;
/// 所有者の権利の SID (S-1-3-4)。
const OWNER_RIGHTS: [u8; 12] = [1, 1, 0, 0, 0, 0, 0, 3, 4, 0, 0, 0];

/// 求める権利。総称の権利は呼ぶ側が先に読み替える。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Desired(pub u32);

/// ファイルなどの物の GENERIC_MAPPING。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Mapping {
    /// GENERIC_READ の読み替え。
    pub read: u32,
    /// GENERIC_WRITE の読み替え。
    pub write: u32,
    /// GENERIC_EXECUTE の読み替え。
    pub execute: u32,
    /// GENERIC_ALL の読み替え。
    pub all: u32,
}

impl Mapping {
    /// 欄の順 (読む・書く・実行・全て) の語から。
    ///
    /// # 契約
    /// - 後: 欄ごとの値 @test(a_mask_is_mapped_in_place)
    #[must_use]
    pub const fn of(words: [u32; 4]) -> Self {
        let [read, write, execute, all] = words;
        Self { read, write, execute, all }
    }

    /// 旗 `mask` の総称の権利を読み替えた旗 (MapGenericMask)。
    ///
    /// # 契約
    /// - 後: 総称の 4 つの旗は消え、立っていた旗の読み替えが足される。他の旗はそのまま @kani(access_masks) @test(sake::guests accesscheck::the_default_host_matches_windows)
    #[must_use]
    pub const fn map(self, mask: u32) -> u32 {
        let [read, write, execute, all] = GENERIC;
        let mut mapped = mask & !(read | write | execute | all);
        if mask & read != 0 {
            mapped |= self.read;
        }
        if mask & write != 0 {
            mapped |= self.write;
        }
        if mask & execute != 0 {
            mapped |= self.execute;
        }
        if mask & all != 0 {
            mapped |= self.all;
        }
        mapped
    }
}

/// 持っている権利と、問う権利。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Held(pub u32);

impl Held {
    /// `desired` を全て持つか (AreAllAccessesGranted)。
    ///
    /// # 契約
    /// - 後: `desired` の旗が全て立っていれば真 @kani(access_masks) @test(sake::guests accesscheck::the_default_host_matches_windows)
    #[must_use]
    pub const fn all(self, Desired(desired): Desired) -> bool {
        self.0 & desired == desired
    }

    /// `desired` のどれかを持つか (AreAnyAccessesGranted)。
    ///
    /// # 契約
    /// - 後: `desired` と重なる旗があれば真 @kani(access_masks) @test(sake::guests accesscheck::the_default_host_matches_windows)
    #[must_use]
    pub const fn any(self, Desired(desired): Desired) -> bool {
        self.0 & desired != 0
    }
}

/// 求める権利の、記述子を見る前に決まる扱い。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Asked {
    /// 総称の権利がある (ERROR_GENERIC_NOT_MAPPED)。
    Generic,
    /// 定義の無い旗がある (権利を与えずに拒む)。
    Undefined,
    /// ACCESS_SYSTEM_SECURITY を求める (SeSecurityPrivilege が要る)。
    SystemSecurity,
    /// 記述子で決まる。
    Listed,
}

impl Desired {
    /// 記述子を見る前の扱い。
    ///
    /// # 契約
    /// - 後: 総称の旗があれば [`Asked::Generic`]、次に定義の無い旗があれば [`Asked::Undefined`]、次に ACCESS_SYSTEM_SECURITY
    ///   があれば [`Asked::SystemSecurity`]、他は [`Asked::Listed`] @kani(access_masks) @test(sake::guests accesscheck::the_default_host_matches_windows)
    #[must_use]
    pub const fn asked(self) -> Asked {
        let [read, write, execute, all] = GENERIC;
        if self.0 & (read | write | execute | all) != 0 {
            Asked::Generic
        } else if self.0 & !(OBJECT | SYSTEM_SECURITY | MAXIMUM_ALLOWED) != 0 {
            Asked::Undefined
        } else if self.0 & SYSTEM_SECURITY != 0 {
            Asked::SystemSecurity
        } else {
            Asked::Listed
        }
    }
}

/// 記述子の、判定に使う所。
#[derive(Clone, Copy, Debug)]
pub struct Guarded<'a> {
    /// 所有者の SID。
    pub owner: &'a [u8],
    /// 許可の一覧 (無いか NULL なら `None`)。
    pub dacl: Option<&'a [u8]>,
}

/// 判定できない訳。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unmeasured {
    /// 一覧が正しくない。
    List,
    /// 許可と拒みの他の種類の項目。
    Entry,
    /// 入るかを測っていない SID。
    Sid,
    /// 拒むためだけの組が所有者。
    Owner,
}

/// 判定の答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Decision {
    /// 与えた権利 (拒めば 0)。
    pub granted: u32,
    /// 求めた権利を全て与えたか。
    pub status: bool,
}

impl Decision {
    /// 拒む答え。
    pub const DENIED: Decision = Decision { granted: 0, status: false };

    /// 持てる権利 `held` のうち、`desired` に与える答え。
    ///
    /// # 契約
    /// - 後: MAXIMUM_ALLOWED があれば、残りの求めた権利が `held` にあり `held` が空でなければ `held` の全て。無ければ、
    ///   求めた権利が空でなく `held` にあれば求めた権利。他は [`Decision::DENIED`] @kani(access_decisions) @test(sake::guests accesscheck::the_default_host_matches_windows)
    #[must_use]
    pub const fn of(Held(held): Held, Desired(desired): Desired) -> Decision {
        let named = desired & !MAXIMUM_ALLOWED;
        if named & !held != 0 {
            return Decision::DENIED;
        }
        let granted = if desired & MAXIMUM_ALLOWED != 0 { held } else { named };
        if granted == 0 { Decision::DENIED } else { Decision { granted, status: true } }
    }
}

/// 一覧の一つの項目の、判定に使う所。
#[derive(Clone, Copy)]
struct Entry<'a> {
    deny: bool,
    mask: u32,
    sid: &'a [u8],
}

/// 一覧 `list` の、この物に効く項目。
///
/// # 契約
/// - 拒む: 正しくない一覧は [`Unmeasured::List`]、許可と拒みの他の種類は [`Unmeasured::Entry`]
/// - 後: 継ぐためだけの項目を除いた順の並び @test(sake::guests accesscheck::the_default_host_matches_windows)
fn effective(list: &[u8]) -> Result<Vec<Entry<'_>>, Unmeasured> {
    if acl::verdict(list) != acl::Verdict::Valid {
        return Err(Unmeasured::List);
    }
    let mut effective = Vec::new();
    for ace in acl::entries(list).ok_or(Unmeasured::List)? {
        let Some((&[kind, flags, _, _, m0, m1, m2, m3], sid)) = ace.split_first_chunk::<8>() else { return Err(Unmeasured::List) };
        let deny = match kind {
            acl::ALLOWED => false,
            acl::DENIED => true,
            _ => return Err(Unmeasured::Entry),
        };
        if flags & INHERIT_ONLY == 0 {
            let len = sid.get(1).map(|count| crate::sid::len(*count)).ok_or(Unmeasured::List)?;
            effective.push(Entry { deny, mask: u32::from_le_bytes([m0, m1, m2, m3]), sid: sid.get(..len).ok_or(Unmeasured::List)? });
        }
    }
    Ok(effective)
}

/// 記述子 `guarded` に、上げたか `elevated` のトークンが `desired` を求めた答え。
///
/// # 契約
/// - 拒む: [`Unmeasured`] のとおり
/// - 後: 一覧が無ければ、求めた権利をそのまま与える (MAXIMUM_ALLOWED なら `mapping` の全ての権利も)。一覧があれば、所有者なら
///   READ_CONTROL と WRITE_DAC を先に持ち (所有者の権利の SID の項目があれば持たない)、項目を順に見て、まだ拒まれていない
///   旗を許し、まだ許されていない旗を拒む。答えは [`Decision::of`] @test(sake::guests accesscheck::the_default_host_matches_windows)
pub fn decide(guarded: Guarded<'_>, desired: Desired, Mapping { all, .. }: Mapping, elevated: bool) -> Result<Decision, Unmeasured> {
    let owns = match member(guarded.owner, elevated).ok_or(Unmeasured::Sid)? {
        Member::Yes => true,
        Member::No => false,
        Member::DenyOnly => return Err(Unmeasured::Owner),
    };
    let Some(list) = guarded.dacl else {
        let named = desired.0 & !MAXIMUM_ALLOWED;
        let held = if desired.0 & MAXIMUM_ALLOWED != 0 { all | named } else { named };
        return Ok(Decision::of(Held(held), desired));
    };
    let entries = effective(list)?;
    let restated = entries.iter().any(|entry| entry.sid == OWNER_RIGHTS);
    let mut allowed = if owns && !restated { OWNER } else { 0 };
    let mut denied = 0;
    for Entry { deny, mask, sid } in entries {
        let applies = if sid == OWNER_RIGHTS {
            owns
        } else {
            match member(sid, elevated).ok_or(Unmeasured::Sid)? {
                Member::Yes => true,
                Member::DenyOnly => deny,
                Member::No => false,
            }
        };
        if applies && deny {
            denied |= mask & !allowed;
        } else if applies {
            allowed |= mask & !denied;
        }
    }
    Ok(Decision::of(Held(allowed), desired))
}
