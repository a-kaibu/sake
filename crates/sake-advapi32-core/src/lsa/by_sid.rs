//! `LsaLookupSids` (Windows 実機 guest/lsaquery.golden)。

#[cfg(test)]
mod tests;

use sake_winapi::word::Word;
use sake_winapi::alloc::Allocate;
use sake_winapi::args::{Handle, Number};
use sake_winapi::guest::{Guest, Ptr, Va};
use sake_winapi::portable::WordOut;
use sake_winapi::step::{Answer, Halt, Operation, Step};

use super::blocks::Field;
use super::by_name::{MOST, NONE, Outs, UNKNOWN_USE, Tally, mapped};
use super::call::{Block, INVALID_HANDLE, Lsa, Pending, access, finish, give, point, unknown, width};
use super::domains::{Domain, domain_of, index_of, list, parent};
use super::names::INVALID_SERVER_STATE;
use super::query::INVALID_PARAMETER;
use super::sids::read_sid;
use crate::account::{Account, MACHINE_NAME};
use crate::cases::LsaCase;
use crate::sid::text::text_of;

/// POLICY_LOOKUP_NAMES。
const LOOKUP_NAMES: u32 = 0x0800;
/// 既知のアカウントを持つ権限。これらの下の無い SID の答えは測っていない。
const KNOWN_AUTHORITIES: [u8; 8] = [0, 1, 2, 3, 5, 15, 16, 18];

/// SID の指すもの。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Subject {
    /// 知っているアカウントと領域。
    Known(&'static Account, Domain),
    /// 台帳のある領域の下の無い番号。
    Unlisted(Domain, u32),
    /// 領域の分からない SID。
    Loose(Vec<u8>),
}

/// SID のバイト `sid` の指すもの。
///
/// # 契約
/// - 拒む: 測っていない領域の下の SID は `None`
/// - 後: 知っているアカウントはその SID のもの、台帳のある領域の無い番号は番号、知らない権限の SID はそのまま @test(a_known_sid_names_its_account)
#[must_use]
pub fn subject_of(sid: &[u8]) -> Option<Subject> {
    if let Some(account) = Account::by_sid(sid) {
        return Some(Subject::Known(account, domain_of(account)?));
    }
    let above = parent(sid);
    let builtin = Domain { name: "BUILTIN".to_owned(), sid: super::domains::builtin_sid() };
    let machine = Domain { name: MACHINE_NAME.to_owned(), sid: super::domains::machine_sid() };
    if let Some(domain) = [builtin, machine].into_iter().find(|domain| above.as_ref() == Some(&domain.sid)) {
        return Some(Subject::Unlisted(domain, u32::from_le_bytes(*sid.last_chunk::<4>()?)));
    }
    let authority = *sid.get(7)?;
    (!KNOWN_AUTHORITIES.contains(&authority)).then(|| Subject::Loose(sid.to_vec()))
}

/// 引いた SID の一つ。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Named {
    /// SID_NAME_USE。
    pub kind: u32,
    /// 名前の欄。
    pub name: Field,
    /// 参照する領域の位置。無ければ [`NONE`]。
    pub domain: u32,
}

impl Named {
    /// `LSA_TRANSLATED_NAME` の欄。
    #[must_use]
    pub fn fields(&self) -> Vec<Field> {
        vec![Field::Word(self.kind), self.name.clone(), Field::Word(self.domain), Field::End]
    }
}

impl Subject {
    /// 参照する領域。
    const fn domain(&self) -> Option<&Domain> {
        match self {
            Self::Known(_, domain) | Self::Unlisted(domain, _) => Some(domain),
            Self::Loose(_) => None,
        }
    }
}

/// 名前の欄。台帳のある領域の名前は終わりの 0 の分を持たない。
fn name_field(name: &str, domain: Option<&Domain>) -> Field {
    if domain.is_some_and(Domain::holds_accounts) { Field::Counted(name.to_owned()) } else { Field::Text(Some(name.to_owned())) }
}

/// 参照する領域の一覧。台帳の無い領域が先で、台帳のある領域が後。
///
/// # 契約
/// - 後: 台帳のある領域は、無い領域より後 @test(account_domains_come_last)
#[must_use]
pub fn referenced(subjects: &[Subject]) -> Vec<Domain> {
    let mut domains = Vec::new();
    for held in [false, true] {
        for subject in subjects {
            if let Some(domain) = subject.domain()
                && domain.holds_accounts() == held
            {
                index_of(&mut domains, domain.clone());
            }
        }
    }
    domains
}

/// SID の指すものを、参照する領域の一覧と名前の並びにする。
///
/// # 契約
/// - 後: 並びは SID と同じ数で、位置は一覧の中か [`NONE`] @test(every_sid_points_into_the_domain_list)
#[must_use]
pub fn translate(subjects: &[Subject]) -> (Vec<Domain>, Vec<Named>) {
    let mut domains = referenced(subjects);
    let any = subjects.iter().any(|subject| matches!(subject, Subject::Known(..)));
    let named = subjects
        .iter()
        .map(|subject| match subject {
            Subject::Known(account, domain) => {
                let name = name_field(account.name, Some(domain));
                Named { kind: account.kind.code(), name, domain: index_of(&mut domains, domain.clone()) }
            }
            // 無い番号は、一つでも引けた時だけ番号を名前にする。
            Subject::Unlisted(domain, number) => {
                let name = if any { Field::Text(Some(format!("{number:08X}"))) } else { Field::Counted(String::new()) };
                Named { kind: UNKNOWN_USE, name, domain: index_of(&mut domains, domain.clone()) }
            }
            Subject::Loose(sid) => Named { kind: UNKNOWN_USE, name: Field::Text(Some(text_of(sid))), domain: NONE },
        })
        .collect();
    (domains, named)
}

/// `count` 個の SID の番地の並びを読み、指すものを調べる。
fn read_subjects(guest: &mut Guest<'_>, at: Va, count: u32, pointers: Word) -> Result<Vec<Subject>, Halt> {
    let size = match pointers {
        Word::Narrow => 4_u32,
        Word::Wide => 8,
    };
    let unmeasured = || Halt::Refused(LsaCase::AccountDomain.into());
    let mut subjects = Vec::new();
    for index in 0..count {
        let sid = u32::from_le_bytes(guest.read(Va::new(at.get().wrapping_add(index.wrapping_mul(size))))?);
        let sid = read_sid(guest, Va::new(sid))?.ok_or_else(unmeasured)?;
        subjects.push(subject_of(&sid).ok_or_else(unmeasured)?);
    }
    Ok(subjects)
}

/// `LsaLookupSids(PolicyHandle, Count, Sids, ReferencedDomains, Names)`。
pub struct LookupSids;

impl Operation for LookupSids {
    type Args = (Handle, Number, Ptr, WordOut, WordOut);
    type State<'a> = Lsa<'a>;
    type Ask = Allocate;
    type Next = Pending;

    fn start(state: Lsa<'_>, (handle, count, sids, domains, names): Self::Args) -> Result<Step<Allocate, Pending>, Halt> {
        let mut guest = state.guest;
        let outs = Outs { domains, translated: names };
        let granted = match access(state.policies, handle.0) {
            Ok(granted) => granted,
            // 領域の一覧の受け取る所には触れない。
            Err(Some(INVALID_HANDLE)) => {
                point(&mut guest, outs.translated, 0)?;
                return Ok(Step::Done(Answer::new(INVALID_HANDLE)));
            }
            Err(Some(_)) => return Err(Halt::Refused(LsaCase::ClosedLookup.into())),
            Err(None) => return Err(unknown()),
        };
        if granted.0 & LOOKUP_NAMES == 0 {
            point(&mut guest, outs.domains, 0)?;
            point(&mut guest, outs.translated, 0)?;
            return Ok(Step::Done(Answer::new(INVALID_SERVER_STATE)));
        }
        if count.0 == 0 {
            point(&mut guest, outs.translated, 0)?;
            return Ok(Step::Done(Answer::new(INVALID_PARAMETER)));
        }
        if count.0 > MOST {
            return Err(Halt::Refused(LsaCase::TooMany.into()));
        }
        let subjects = read_subjects(&mut guest, sids.near().ok_or(Halt::Refused(LsaCase::AccountDomain.into()))?, count.0, width(outs.domains))?;
        let mut found = 0_u32;
        for subject in &subjects {
            if matches!(subject, Subject::Known(..)) {
                found = found.saturating_add(1);
            }
        }
        let (domains, named) = translate(&subjects);
        let rows = named.iter().flat_map(Named::fields).collect();
        let blocks = vec![Block { out: outs.domains, fields: list(&domains) }, Block { out: outs.translated, fields: rows }];
        give(blocks, mapped(Tally { found, total: count.0 }), None)
    }

    fn resume(state: Lsa<'_>, next: Pending, reply: Option<Vec<u32>>) -> Result<Step<Allocate, Pending>, Halt> {
        finish(state.guest, next, reply)
    }
}
