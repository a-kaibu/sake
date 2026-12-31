//! `LsaLookupNames`・`LsaLookupNames2` (Windows 実機 guest/lsaquery.golden)。名前は [`Account::by_name`] で引く。

#[cfg(test)]
mod tests;

use sake_winapi::word::Word;
use sake_winapi::alloc::Allocate;
use sake_winapi::args::{Handle, Number};
use sake_winapi::guest::{Guest, Ptr, Va};
use sake_num::{Absent, OrAbsent};
use sake_winapi::portable::WordOut;
use sake_winapi::step::{Answer, Halt, Operation, Step};

use super::blocks::Field;
use super::call::{Block, INVALID_HANDLE, Lsa, Pending, access, finish, give, point, unknown, width};
use super::domains::{Domain, domain_of, index_of, list};
use super::names::INVALID_SERVER_STATE;
use crate::account::{Account, Kind};
use crate::cases::LsaCase;

/// POLICY_LOOKUP_NAMES。
const LOOKUP_NAMES: u32 = 0x0800;
/// STATUS_SOME_NOT_MAPPED。
pub const SOME_NOT_MAPPED: u32 = 0x0000_0107;
/// STATUS_NONE_MAPPED。
pub const NONE_MAPPED: u32 = 0xC000_0073;
/// 一度に引く数の上限。
pub const MOST: u32 = 1000;
/// 無い名前の SID_NAME_USE (SidTypeUnknown)。
pub const UNKNOWN_USE: u32 = 8;
/// 領域が無い・番号が無いことを示す値。
pub const NONE: u32 = u32::MAX;

/// 引いた数と全体の数。
#[derive(Clone, Copy, Debug)]
pub struct Tally {
    /// 引けた数。
    pub found: u32,
    /// 尋ねた数。
    pub total: u32,
}

/// 引いた名前の数と全体の数の NTSTATUS。
///
/// # 契約
/// - 後: 全て引ければ 0、一つも引けなければ [`NONE_MAPPED`]、他は [`SOME_NOT_MAPPED`] @test(the_status_counts_what_was_found)
#[must_use]
pub const fn mapped(Tally { found, total }: Tally) -> u32 {
    if found == total {
        0
    } else if found == 0 {
        NONE_MAPPED
    } else {
        SOME_NOT_MAPPED
    }
}

/// 返す SID の形。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Form {
    /// `LSA_TRANSLATED_SID` (領域の下の番号)。
    Relative,
    /// `LSA_TRANSLATED_SID2` (SID)。
    Full,
}

/// 引いた名前の一つ。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Translated {
    /// SID_NAME_USE。
    pub kind: u32,
    /// 参照する領域の位置。無ければ [`NONE`]。
    pub domain: u32,
    /// SID。引けなければ `None`。
    pub sid: Option<Vec<u8>>,
}

impl Translated {
    /// 領域の下の番号。領域そのものは [`NONE`]、引けないものと部分の無い SID は 0。
    ///
    /// # 契約
    /// - 後: 領域の下の SID は最後の部分 @test(the_relative_number_is_the_last_part)
    #[must_use]
    pub fn relative(&self) -> u32 {
        if self.kind == Kind::Domain.code() {
            return NONE;
        }
        let parts = self.sid.as_deref().and_then(|sid| sid.get(8..));
        parts.and_then(<[u8]>::last_chunk::<4>).map(|last| u32::from_le_bytes(*last)).absent(Absent::Windows("lsaquery"), 0)
    }

    /// 返す構造体の欄。
    #[must_use]
    pub fn fields(&self, form: Form) -> Vec<Field> {
        match form {
            Form::Relative => vec![Field::Word(self.kind), Field::Word(self.relative()), Field::Word(self.domain)],
            Form::Full => {
                let sid = self.sid.clone().map(Field::Sid).absent(Absent::NotFound, Field::Null);
                vec![Field::Word(self.kind), sid, Field::Word(self.domain), Field::Word(0), Field::End]
            }
        }
    }
}

/// 名前 `names` を引いて、参照する領域の一覧に足しながら並べる。
///
/// # 契約
/// - 拒む: 領域の SID を測っていないアカウントがあれば `None`
/// - 後: 名前の数だけ並び、引けたものの領域は一覧の中 @test(every_name_points_into_the_domain_list)
#[must_use]
pub fn translate(names: &[String]) -> Option<(Vec<Domain>, Vec<Translated>)> {
    let mut domains = Vec::new();
    let mut translated = Vec::new();
    for name in names {
        translated.push(match Account::by_name(name) {
            Some(account) => {
                let domain = domain_of(account)?;
                Translated { kind: account.kind.code(), domain: index_of(&mut domains, domain), sid: Some(account.sid()) }
            }
            None => Translated { kind: UNKNOWN_USE, domain: NONE, sid: None },
        });
    }
    Some((domains, translated))
}

/// `count` 個の `LSA_UNICODE_STRING` の並びを読む。
fn read_names(guest: &mut Guest<'_>, at: Va, count: u32, pointers: Word) -> Result<Vec<String>, Halt> {
    let (size, buffer_at) = match pointers {
        Word::Narrow => (8_u32, 4_u32),
        Word::Wide => (16, 8),
    };
    let mut names = Vec::new();
    for index in 0..count {
        let entry = at.get().wrapping_add(index.wrapping_mul(size));
        let length = u16::from_le_bytes(guest.read(Va::new(entry))?);
        let buffer = u32::from_le_bytes(guest.read(Va::new(entry.wrapping_add(buffer_at)))?);
        let mut bytes = vec![0; usize::from(length & !1)];
        guest.read_into(Va::new(buffer), &mut bytes)?;
        let (units, _) = bytes.as_chunks::<2>();
        let units: Vec<u16> = units.iter().map(|unit| u16::from_le_bytes(*unit)).collect();
        // アカウントの名前は BMP の文字だけなので、サロゲートを含む名前はどれとも一致しない。
        let name: Option<String> = units.iter().map(|&unit| char::from_u32(u32::from(unit))).collect();
        names.push(name.absent_with(Absent::NotFound, || char::REPLACEMENT_CHARACTER.to_string()));
    }
    Ok(names)
}

/// 二つの受け取る所。
#[derive(Clone, Copy, Debug)]
pub struct Outs {
    /// 参照する領域の一覧。
    pub domains: WordOut,
    /// 引いたものの並び。
    pub translated: WordOut,
}

/// 両方を NULL にして `status` を答える。
fn refused(guest: &mut Guest<'_>, outs: Outs, status: u32) -> Result<Step<Allocate, Pending>, Halt> {
    point(guest, outs.domains, 0)?;
    point(guest, outs.translated, 0)?;
    Ok(Step::Done(Answer::new(status)))
}

/// 名前を引いて、答えのブロックを頼む。
fn lookup(state: Lsa<'_>, handle: Handle, (count, names): (u32, Ptr), outs: Outs, form: Form) -> Result<Step<Allocate, Pending>, Halt> {
    let mut guest = state.guest;
    let granted = match access(state.policies, handle.0) {
        Ok(granted) => granted,
        Err(Some(INVALID_HANDLE)) => return refused(&mut guest, outs, INVALID_HANDLE),
        Err(Some(_)) => return Err(Halt::Refused(LsaCase::ClosedLookup.into())),
        Err(None) => return Err(unknown()),
    };
    if granted.0 & LOOKUP_NAMES == 0 {
        return refused(&mut guest, outs, INVALID_SERVER_STATE);
    }
    if count == 0 {
        return refused(&mut guest, outs, 0);
    }
    if count > MOST {
        return Err(Halt::Refused(LsaCase::TooMany.into()));
    }
    let names = read_names(&mut guest, names.near().ok_or(Halt::Refused(LsaCase::AccountDomain.into()))?, count, width(outs.domains))?;
    let (domains, translated) = translate(&names).ok_or(Halt::Refused(LsaCase::AccountDomain.into()))?;
    let mut found = 0_u32;
    for one in &translated {
        if one.sid.is_some() {
            found = found.saturating_add(1);
        }
    }
    let rows = translated.iter().flat_map(|one| one.fields(form)).collect();
    let blocks = vec![Block { out: outs.domains, fields: list(&domains) }, Block { out: outs.translated, fields: rows }];
    give(blocks, mapped(Tally { found, total: count }), None)
}

/// `LsaLookupNames(PolicyHandle, Count, Names, ReferencedDomains, Sids)`。
pub struct LookupNames;

impl Operation for LookupNames {
    type Args = (Handle, Number, Ptr, WordOut, WordOut);
    type State<'a> = Lsa<'a>;
    type Ask = Allocate;
    type Next = Pending;

    fn start(state: Lsa<'_>, (handle, count, names, domains, translated): Self::Args) -> Result<Step<Allocate, Pending>, Halt> {
        lookup(state, handle, (count.0, names), Outs { domains, translated }, Form::Relative)
    }

    fn resume(state: Lsa<'_>, next: Pending, reply: Option<Vec<u32>>) -> Result<Step<Allocate, Pending>, Halt> {
        finish(state.guest, next, reply)
    }
}

/// `LsaLookupNames2(PolicyHandle, Flags, Count, Names, ReferencedDomains, Sids)`。
pub struct LookupNames2;

impl Operation for LookupNames2 {
    type Args = (Handle, Number, Number, Ptr, WordOut, WordOut);
    type State<'a> = Lsa<'a>;
    type Ask = Allocate;
    type Next = Pending;

    fn start(state: Lsa<'_>, (handle, flags, count, names, domains, translated): Self::Args) -> Result<Step<Allocate, Pending>, Halt> {
        if flags.0 != 0 {
            return Err(Halt::Refused(LsaCase::LookupFlags.into()));
        }
        lookup(state, handle, (count.0, names), Outs { domains, translated }, Form::Full)
    }

    fn resume(state: Lsa<'_>, next: Pending, reply: Option<Vec<u32>>) -> Result<Step<Allocate, Pending>, Halt> {
        finish(state.guest, next, reply)
    }
}
