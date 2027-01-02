//! 明示の項目の並びを一覧に入れる SetEntriesInAcl の計算。
//!
//! 規則は Windows の実機の答え (guest/setacl.golden):
//!
//! - 項目を一つでも入れるなら、権利が 0 の古い項目は落とし、引き継いだ項目 (旗 0x10) は明示の項目の後へ移す。引き継いだ項目は
//!   どの仕方でも変えない。
//! - 明示の古い項目に、許す項目の後の拒む項目があると (順の崩れた一覧)、GRANT と DENY は古い項目にまとめず、足す許しは明示の
//!   項目の最後へ置く。
//! - 足す拒みと監査は一覧の先頭へ頼んだ順に、足す許しは古い一覧の最初の許しがあった所へ頼んだ順に置く。今回足した項目は、同じ
//!   呼び出しの後の項目の相手にならない。
//! - GRANT は同じ持ち主・同じ旗の拒みから権利を落とし、同じ持ち主・同じ旗の許しがあればその全てに権利を足す。DENY は同じ持ち主・
//!   同じ旗の拒みがあればその全てに足す。監査は同じ持ち主・同じ継承の旗で同じ成否の監査があればその全てに足す。
//! - SET は持ち主の許しと拒みを旗によらず除いて足し、REVOKE は持ち主の許しと監査と警報を除く。
//! - 継承の旗に 0x10 のある項目は何もしない。
//! - 素の持ち主は素の項目だけ、型を持つ持ち主 (OBJECTS_AND_SID) は同じ型の型付きの項目だけが相手になる。

pub mod calls;
#[cfg(test)]
mod tests;

mod ace;
mod layout;
pub mod build;
use self::ace::{Ace, Family, family};
pub use self::layout::{Explicit, Position, ObjectsAndSid, ObjectsAndName};

use sake_num::{Absent, OrAbsent as _};

use crate::account::{Account, USER_NAME};

/// 一覧の頭の大きさ。
const HEAD: usize = 8;
/// 引き継いだ項目の旗 (INHERITED_ACE)。
const INHERITED: u8 = 0x10;
/// 継承の旗 (OBJECT_INHERIT から INHERITED まで)。
const INHERITANCE: u8 = 0x1F;
/// 監査の成功の旗。
const SUCCESS: u8 = 0x40;
/// 監査の失敗の旗。
const FAILURE: u8 = 0x80;

/// 入れる仕方 (ACCESS_MODE)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// GRANT_ACCESS。
    Grant,
    /// SET_ACCESS。
    Set,
    /// DENY_ACCESS。
    Deny,
    /// REVOKE_ACCESS。
    Revoke,
    /// SET_AUDIT_SUCCESS。
    AuditSuccess,
    /// SET_AUDIT_FAILURE。
    AuditFailure,
}

impl Mode {
    /// 番号 `number` の仕方。NOT_USED_ACCESS と知らない番号は `None`。
    #[must_use]
    pub const fn of(number: u32) -> Option<Self> {
        match number {
            1 => Some(Self::Grant),
            2 => Some(Self::Set),
            3 => Some(Self::Deny),
            4 => Some(Self::Revoke),
            5 => Some(Self::AuditSuccess),
            6 => Some(Self::AuditFailure),
            _ => None,
        }
    }
}

/// 継承の旗。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Inheritance(u8);

impl Inheritance {
    /// 旗の語 `bits`。0x1F を超えるビットがあれば `None`。
    #[must_use]
    pub fn of(bits: u32) -> Option<Self> {
        u8::try_from(bits).ok().filter(|bits| bits & !INHERITANCE == 0).map(Self)
    }
}

/// 持ち主。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Trustee {
    /// 型付きの項目の、権利と SID の間のバイト (ObjectsPresent と GUID)。素の持ち主は `None`。
    pub object: Option<Vec<u8>>,
    /// SID のバイト。
    pub sid: Vec<u8>,
}

impl Trustee {
    /// 素の持ち主。
    #[must_use]
    pub const fn plain(sid: Vec<u8>) -> Self {
        Self { object: None, sid }
    }

    /// 名前 `name` の持ち主: `CURRENT_USER` (大小文字は問わない) は今の利用者、他は [`Account::by_name`]。
    #[must_use]
    pub fn named(name: &str) -> Option<Self> {
        let account = Account::by_name(if name.eq_ignore_ascii_case("CURRENT_USER") { USER_NAME } else { name });
        account.map(|account| Self::plain(account.sid()))
    }
}

/// 入れる項目。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    /// 権利。
    pub mask: u32,
    /// 仕方。
    pub mode: Mode,
    /// 継承の旗。
    pub inheritance: Inheritance,
    /// 持ち主。
    pub trustee: Trustee,
}

/// 組み立て中の一覧。
struct Draft {
    /// 明示の古い項目。
    old: Vec<Ace>,
    /// 足す拒みと監査。
    front: Vec<Ace>,
    /// 足す許し。
    allows: Vec<Ace>,
    /// 古い項目の順が崩れていないか。
    ordered: bool,
}

impl Draft {
    /// 持ち主が `trustee` の、組 `wanted` で `fits` の古い項目の全てに権利 `mask` を足す。一つでもあれば真。
    fn widen(&mut self, trustee: &Trustee, wanted: Family, fits: impl Fn(u8) -> bool, mask: u32) -> bool {
        let mut found = false;
        for ace in &mut self.old {
            if family(ace.kind).0 == wanted && fits(ace.flags) && ace.held_by(trustee) {
                ace.mask |= mask;
                found = true;
            }
        }
        found
    }

    fn apply(&mut self, Entry { mask, mode, inheritance: Inheritance(flags), trustee }: &Entry) {
        let (mask, flags) = (*mask, *flags);
        if flags & INHERITED != 0 {
            return;
        }
        let same = |old: u8| old == flags;
        match mode {
            Mode::Grant => {
                self.old.retain_mut(|ace| {
                    if family(ace.kind).0 != Family::Deny || !same(ace.flags) || !ace.held_by(trustee) {
                        return true;
                    }
                    ace.mask &= !mask;
                    ace.mask != 0
                });
                if !(self.ordered && self.widen(trustee, Family::Allow, same, mask)) {
                    self.allows.push(Ace::new(Family::Allow, flags, mask, trustee));
                }
            }
            Mode::Set => {
                self.old.retain(|ace| !(matches!(family(ace.kind).0, Family::Allow | Family::Deny) && ace.held_by(trustee)));
                self.allows.push(Ace::new(Family::Allow, flags, mask, trustee));
            }
            Mode::Deny => {
                if !(self.ordered && self.widen(trustee, Family::Deny, same, mask)) {
                    self.front.push(Ace::new(Family::Deny, flags, mask, trustee));
                }
            }
            Mode::Revoke => self.old.retain(|ace| !(matches!(family(ace.kind).0, Family::Allow | Family::Audit | Family::Alarm) && ace.held_by(trustee))),
            Mode::AuditSuccess | Mode::AuditFailure => {
                let bit = if *mode == Mode::AuditSuccess { SUCCESS } else { FAILURE };
                if !self.widen(trustee, Family::Audit, |old| old & INHERITANCE == flags && old & bit != 0, mask) {
                    self.front.push(Ace::new(Family::Audit, flags | bit, mask, trustee));
                }
            }
        }
    }
}

/// 古い一覧のバイト (正しい一覧)。無ければ `None`。
#[derive(Clone, Copy, Debug)]
pub struct Old<'a>(pub Option<&'a [u8]>);

/// 古い一覧 `old` に項目 `entries` を順に入れた一覧のバイト (大きさの分)。大きさが 0xFFFF を超えるなら `None`。
///
/// 大きさは古い大きさ (無ければ頭の 8) から除いた項目を引き、足した項目を足したもの。版は古い版 (無ければ 2) で、型付きの項目を
/// 足せば 4。
#[must_use]
pub fn merged(Old(old): Old<'_>, entries: &[Entry]) -> Option<Vec<u8>> {
    let head = old.and_then(|old| old.first_chunk::<HEAD>()).copied();
    let [mut revision, _, low, high, count_low, count_high, _, _] = head.absent(Absent::Omitted, [2, 0, 8, 0, 0, 0, 0, 0]);
    let mut rest = old.and_then(|old| old.get(HEAD..)).absent_default(Absent::Omitted);
    let mut kept = Vec::new();
    let mut inherited = Vec::new();
    let mut size = usize::from(u16::from_le_bytes([low, high]));
    for _ in 0..u16::from_le_bytes([count_low, count_high]) {
        let (ace, after) = Ace::split(rest)?;
        rest = after;
        size = size.checked_sub(ace.size())?;
        if ace.mask == 0 {
            continue;
        }
        if ace.inherited() { inherited.push(ace) } else { kept.push(ace) }
    }
    let mut allowed = false;
    let mut ordered = true;
    for ace in &mut kept {
        let held = family(ace.kind).0;
        allowed |= held == Family::Allow;
        ace.leading = !allowed;
        ordered &= !(allowed && held == Family::Deny);
    }
    let mut draft = Draft { old: kept, front: Vec::new(), allows: Vec::new(), ordered };
    for entry in entries {
        draft.apply(entry);
    }
    let Draft { old: mut kept, front, allows, .. } = draft;
    // 足す許しは、順の崩れていない一覧では古い一覧の最初の許しがあった所、崩れていれば明示の項目の最後。
    let place = if ordered { kept.iter().filter(|ace| ace.leading).count() } else { kept.len() };
    let tail = kept.split_off(place);
    let aces: Vec<Ace> = front.into_iter().chain(kept).chain(allows).chain(tail).chain(inherited).collect();
    let mut list = Vec::new();
    for ace in &aces {
        ace.write(&mut list)?;
        size = size.checked_add(ace.size())?;
        if family(ace.kind).1 {
            revision = revision.max(4);
        }
    }
    let [low, high] = u16::try_from(size).ok()?.to_le_bytes();
    let [count_low, count_high] = u16::try_from(aces.len()).ok()?.to_le_bytes();
    let mut acl = vec![revision, 0, low, high, count_low, count_high, 0, 0];
    acl.append(&mut list);
    acl.resize(size.max(acl.len()), 0);
    Some(acl)
}
