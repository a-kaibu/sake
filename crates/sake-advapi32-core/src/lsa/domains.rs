//! 名前と SID の引きが返す、参照する領域の一覧。

#[cfg(test)]
mod tests;

use super::blocks::Field;
use crate::account::{Account, Kind, MACHINE_NAME, MACHINE_SID};

/// SID の版と部分の数の後の、権限の 6 バイトの終わり。
const HEAD: usize = 8;

/// 機械の SID のバイト。
#[must_use]
pub fn machine_sid() -> Vec<u8> {
    [1, 4, 0, 0, 0, 0, 0, 5].into_iter().chain(MACHINE_SID.iter().flat_map(|part| part.to_le_bytes())).collect()
}

/// BUILTIN の領域の SID。
#[must_use]
pub fn builtin_sid() -> Vec<u8> {
    vec![1, 1, 0, 0, 0, 0, 0, 5, 32, 0, 0, 0]
}

/// 参照する領域。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Domain {
    /// 名前 (Everyone の領域は空)。
    pub name: String,
    /// SID。
    pub sid: Vec<u8>,
}

impl Domain {
    /// アカウントの台帳を持つ領域 (BUILTIN と機械) か。
    ///
    /// # 契約
    /// - 後: SID が BUILTIN か機械のもの @test(an_account_lies_one_step_below_its_domain)
    #[must_use]
    pub fn holds_accounts(&self) -> bool {
        self.sid == builtin_sid() || self.sid == machine_sid()
    }
}

/// SID の一つ上 (部分を一つ減らしたもの)。部分が無ければ `None`。
///
/// # 契約
/// - 拒む: 部分の無い SID は `None`
/// - 後: 版と権限は同じで、部分は一つ少ない @test(an_account_lies_one_step_below_its_domain)
#[must_use]
pub fn parent(sid: &[u8]) -> Option<Vec<u8>> {
    let count = sid.get(1).copied()?.checked_sub(1)?;
    let mut parent = sid.get(..sid.len().checked_sub(4)?.max(HEAD))?.to_vec();
    *parent.get_mut(1)? = count;
    Some(parent)
}

/// アカウント `account` の SID と、参照する領域。
///
/// # 契約
/// - 拒む: 測っていない形の領域 (BUILTIN と機械のほかの部分のある領域、BUILTIN と機械のほかの領域そのもの) は `None`
/// - 後: 領域そのものは自身、他は SID の一つ上 @test(an_account_lies_one_step_below_its_domain)
#[must_use]
pub fn domain_of(account: &Account) -> Option<Domain> {
    let sid = account.sid();
    if account.kind == Kind::Domain {
        let held = Domain { name: account.domain.to_owned(), sid };
        return (held.holds_accounts() && (account.domain == MACHINE_NAME || account.name == account.domain)).then_some(held);
    }
    let above = Domain { name: account.domain.to_owned(), sid: parent(&sid)? };
    (above.sid.get(1) == Some(&0) || above.holds_accounts()).then_some(above)
}

/// `domains` の中の `domain` の位置。無ければ後ろに足す。
///
/// # 契約
/// - 後: 返した位置の SID は `domain` のもので、同じ SID は一度だけ @test(a_domain_is_listed_once)
pub fn index_of(domains: &mut Vec<Domain>, domain: Domain) -> u32 {
    let mut at = 0_u32;
    for held in domains.iter() {
        if held.sid == domain.sid {
            return at;
        }
        at = at.saturating_add(1);
    }
    domains.push(domain);
    at
}

/// `LSA_REFERENCED_DOMAIN_LIST` の欄。
#[must_use]
pub fn list(domains: &[Domain]) -> Vec<Field> {
    let rows: Vec<Field> = domains.iter().flat_map(|domain| [Field::Text(Some(domain.name.clone())), Field::Sid(domain.sid.clone()), Field::End]).collect();
    let count = domains.iter().fold(0_u32, |count, _| count.saturating_add(1));
    let entries = if rows.is_empty() { Field::Null } else { Field::Array(rows) };
    vec![Field::Word(count), entries]
}
