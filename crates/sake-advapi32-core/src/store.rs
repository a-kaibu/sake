//! 資格情報の置き場 (CredWrite・CredRead・CredDelete・CredEnumerate・CredReadDomainCredentials)。
//!
//! 置き場はログオンのあいだの資格情報を、書いた順に持つ。名前の照合は大文字と小文字を区別しない。答えの出所は
//! guest/credstore.golden (Windows 実機)。

pub mod image;
#[cfg(test)]
mod tests;

use sake_kernel32_core::ctype::upper;
use sake_save::Save;

use crate::marshal::{Credential, unmarshal};

/// CredWrite の旗 CRED_PRESERVE_CREDENTIAL_BLOB。
const PRESERVE: u32 = 1;
/// CredRead・CredDelete が受ける旗のビット。
const NAMED_FLAGS: u32 = 3;
/// CredEnumerate の CRED_ENUMERATE_ALL_CREDENTIALS。
const ENUMERATE_ALL: u32 = 1;
/// CredReadDomainCredentials の CRED_CACHE_TARGET_INFORMATION。
const CACHE_TARGET: u32 = 1;
/// 返す CREDENTIAL の Flags の CRED_FLAGS_WILDCARD_MATCH。
pub const WILDCARD_MATCH: u32 = 0x20;
/// 書く CREDENTIAL の Flags で受けるビット (CRED_FLAGS_PASSWORD_FOR_CERT・PROMPT_NOW。どちらも残らない)。
const WRITABLE_FLAGS: u32 = 3;

/// 対象の名前の長さの上限 (終わりの 0 を除く単位の数)。
const MOST_TARGET: usize = 32_766;
/// 注釈と別名の長さの上限。
const MOST_TEXT: usize = 255;
/// 利用者の名前の長さの上限。
const MOST_USER: usize = 512;
/// blob の大きさの上限。
pub const MOST_BLOB: usize = 2560;
/// 属性の値の大きさの上限。
pub const MOST_VALUE: usize = 256;
/// 名前の `.` で区切った一つの部分の長さの上限。
const MOST_LABEL: usize = 63;
/// `.` で区切った名前の全体の長さの上限。
const MOST_DOTTED: usize = 253;
/// domain の種類の対象の名前を引くときの長さの上限。
const MOST_ASKED: usize = 256;
/// 利用者の名前の、分野の無い名前の長さの上限。
const MOST_NAME: usize = 256;
/// 属性のキーワードの長さの上限。
const MOST_KEYWORD: usize = 256;
/// 属性の数の上限。
pub const MOST_ATTRIBUTES: u32 = 64;

/// 資格情報の種類 (CRED_TYPE)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Kind {
    /// CRED_TYPE_GENERIC (1)。
    #[save(1)]
    Generic,
    /// CRED_TYPE_DOMAIN_PASSWORD (2)。
    #[save(2)]
    DomainPassword,
    /// CRED_TYPE_DOMAIN_CERTIFICATE (3)。
    #[save(3)]
    DomainCertificate,
    /// CRED_TYPE_DOMAIN_VISIBLE_PASSWORD (4)。
    #[save(4)]
    DomainVisible,
    /// CRED_TYPE_GENERIC_CERTIFICATE (5)。
    #[save(5)]
    GenericCertificate,
}

impl Kind {
    /// 番号の種類。
    ///
    /// # 契約
    /// - 拒む: 1 から 5 の他は `None` (6 の CRED_TYPE_DOMAIN_EXTENDED も実機は受けない) @test(every_written_credential_reads_back)
    #[must_use]
    pub const fn from_number(number: u32) -> Option<Self> {
        match number {
            1 => Some(Self::Generic),
            2 => Some(Self::DomainPassword),
            3 => Some(Self::DomainCertificate),
            4 => Some(Self::DomainVisible),
            5 => Some(Self::GenericCertificate),
            _ => None,
        }
    }

    /// 種類の番号。
    #[must_use]
    pub const fn number(self) -> u32 {
        match self {
            Self::Generic => 1,
            Self::DomainPassword => 2,
            Self::DomainCertificate => 3,
            Self::DomainVisible => 4,
            Self::GenericCertificate => 5,
        }
    }

    /// 同じ名前を置く場所。汎用と domain の見えるパスワードは一つの場所を分け合う (guest/credstore.golden の 14・41 の組)。
    #[must_use]
    const fn slot(self) -> u8 {
        match self {
            Self::Generic | Self::DomainVisible => 1,
            Self::DomainPassword => 2,
            Self::DomainCertificate => 3,
            Self::GenericCertificate => 5,
        }
    }

    /// 名前の形を調べ、`分野\名前` を分野で引く種類 (domain のパスワードと証明書)。
    #[must_use]
    const fn is_domain(self) -> bool {
        matches!(self, Self::DomainPassword | Self::DomainCertificate)
    }
}

/// 残る長さ (CRED_PERSIST)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Persist {
    /// CRED_PERSIST_SESSION (1)。
    #[save(1)]
    Session,
    /// CRED_PERSIST_LOCAL_MACHINE (2)。
    #[save(2)]
    LocalMachine,
    /// CRED_PERSIST_ENTERPRISE (3)。
    #[save(3)]
    Enterprise,
}

impl Persist {
    /// 番号の長さ。
    ///
    /// # 契約
    /// - 拒む: 1 から 3 の他は `None` @test(every_written_credential_reads_back)
    #[must_use]
    pub const fn from_number(number: u32) -> Option<Self> {
        match number {
            1 => Some(Self::Session),
            2 => Some(Self::LocalMachine),
            3 => Some(Self::Enterprise),
            _ => None,
        }
    }

    /// 長さの番号。
    #[must_use]
    pub const fn number(self) -> u32 {
        match self {
            Self::Session => 1,
            Self::LocalMachine => 2,
            Self::Enterprise => 3,
        }
    }
}

/// 資格情報の属性 (CREDENTIAL_ATTRIBUTE)。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Attribute {
    /// キーワード。
    #[save(1)]
    pub keyword: Vec<u16>,
    /// Flags。
    #[save(2)]
    pub flags: u32,
    /// 値。
    #[save(3)]
    pub value: Vec<u8>,
}

/// 置き場の資格情報。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Stored {
    /// 種類。
    #[save(1)]
    pub kind: Kind,
    /// 残る長さ。
    #[save(2)]
    pub persist: Persist,
    /// 対象の名前。
    #[save(3)]
    pub target: Vec<u16>,
    /// 注釈。空は持たない。
    #[save(4)]
    pub comment: Option<Vec<u16>>,
    /// 書いた時刻 (FILETIME)。
    #[save(5)]
    pub written: u64,
    /// 秘密のバイトの並び。
    #[save(6)]
    pub blob: Vec<u8>,
    /// 属性。
    #[save(7)]
    pub attributes: Vec<Attribute>,
    /// 別名。空は持たない。
    #[save(8)]
    pub alias: Option<Vec<u16>>,
    /// 利用者の名前。空は持たない。
    #[save(9)]
    pub user: Option<Vec<u16>>,
}

/// 書く資格情報 (CREDENTIAL の、番号を調べる前の中身)。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Draft {
    /// Flags。
    pub flags: u32,
    /// Type。
    pub kind: u32,
    /// Persist。
    pub persist: u32,
    /// TargetName。
    pub target: Option<Vec<u16>>,
    /// Comment。
    pub comment: Option<Vec<u16>>,
    /// CredentialBlob。
    pub blob: Vec<u8>,
    /// Attributes。
    pub attributes: Vec<(Option<Vec<u16>>, u32, Vec<u8>)>,
    /// TargetAlias。
    pub alias: Option<Vec<u16>>,
    /// UserName。
    pub user: Option<Vec<u16>>,
}

/// 断る理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// ERROR_INVALID_PARAMETER。
    Parameter,
    /// ERROR_INVALID_FLAGS。
    Flags,
    /// ERROR_NOT_FOUND。
    NotFound,
    /// ERROR_BAD_USERNAME。
    UserName,
    /// RPC_X_BAD_STUB_DATA (blob と属性の値が大きすぎる)。
    StubData,
    /// RPC_S_INVALID_BOUND (文字列が長すぎる)。
    Bound,
    /// SCARD_E_NO_SUCH_CERTIFICATE (domain の証明書の PIN を置く、証明書の無い名前)。
    NoCertificate,
}

impl Stored {
    /// 列挙で返す名前。全部を並べるときは種類ごとの前置きを付ける。
    ///
    /// # 契約
    /// - 後: `all` なら汎用と汎用の証明書は `LegacyGeneric:target=`、domain のパスワードと証明書は `Domain:target=` を前に置く @test(sake::guests credstore::the_default_host_matches_windows) @test(listed_names_carry_the_namespace)
    #[must_use]
    pub fn listed_name(&self, all: bool) -> Vec<u16> {
        let prefix = match (all, self.kind) {
            (true, Kind::Generic | Kind::GenericCertificate) => "LegacyGeneric:target=",
            (true, Kind::DomainPassword | Kind::DomainCertificate) => "Domain:target=",
            (true, Kind::DomainVisible) | (false, _) => "",
        };
        prefix.encode_utf16().chain(self.target.iter().copied()).collect()
    }

    /// 読み出しで返す blob。domain のパスワードは返さない。
    ///
    /// # 契約
    /// - 後: domain のパスワードは空、他は書いた中身 @test(domain_passwords_are_not_returned)
    #[must_use]
    pub fn returned_blob(&self) -> &[u8] {
        match self.kind {
            Kind::DomainPassword => &[],
            Kind::Generic | Kind::DomainCertificate | Kind::DomainVisible | Kind::GenericCertificate => &self.blob,
        }
    }
}

/// 引いた資格情報。
#[derive(Clone, Copy, Debug)]
pub struct Found<'a> {
    /// 置き場の資格情報。
    pub stored: &'a Stored,
    /// 返す Flags ([`WILDCARD_MATCH`] か 0)。
    pub flags: u32,
}

/// 名前を大文字にした写し。
fn fold(units: &[u16]) -> Vec<u16> {
    units.iter().map(|&unit| upper(unit)).collect()
}

/// domain の種類の名前の、末尾の一つの点を除いたもの。
fn without_dot(name: &[u16]) -> &[u16] {
    name.strip_suffix(&[u16::from(b'.')]).map_or(name, |rest| rest)
}

/// 同じ資格情報を指す名前。domain の種類は `\` の前だけで引く。
fn identity(kind: Kind, name: &[u16]) -> Vec<u16> {
    let name = if kind.is_domain() { name.split(|&unit| unit == u16::from(b'\\')).next().map_or(name, |head| head) } else { name };
    fold(name)
}

/// 利用者と domain の対象の名前に使えない字。
fn is_forbidden(unit: u16) -> bool {
    unit < 0x20 || "\"*+,/:;<=>?[]|".encode_utf16().any(|forbidden| forbidden == unit)
}

/// 名前の一つの部分の形: 使えない字が無く、点と空白だけではない。
///
/// # 契約
/// - 後: 形が合えば真 @test(user_names_need_both_sides)
fn part_fits(part: &[u16]) -> bool {
    let (dot, space) = (u16::from(b'.'), u16::from(b' '));
    !part.iter().any(|&unit| is_forbidden(unit)) && part.iter().any(|&unit| unit != dot && unit != space)
}

/// `.` で区切った部分がどれも [`MOST_LABEL`] 単位以下で、全体が [`MOST_DOTTED`] 単位以下。
fn labels_fit(name: &[u16]) -> bool {
    name.len() <= MOST_DOTTED && name.split(|&unit| unit == u16::from(b'.')).all(|label| label.len() <= MOST_LABEL)
}

/// domain の種類の対象の名前を引くときの形。`*` は全体か `*.` で始まる形か `*Session` だけで、`\` は端でない所に一つまで。
/// 空白は通す。
///
/// # 契約
/// - 拒む: 形が違えば偽 @test(domain_names_hold_their_shape)
fn domain_name_shaped(name: &[u16]) -> bool {
    let (star, slash, space) = (u16::from(b'*'), u16::from(b'\\'), u16::from(b' '));
    if fold(name) == "*SESSION".encode_utf16().collect::<Vec<u16>>() {
        return true;
    }
    let rest = after_wildcard(name);
    let mut parts = rest.split(|&unit| unit == slash);
    let parts_fit = match (parts.next(), parts.next(), parts.next()) {
        (Some(_), None, None) => true,
        (Some(head), Some(tail), None) => !head.is_empty() && !tail.is_empty(),
        _ => false,
    };
    parts_fit && !rest.iter().any(|&unit| unit != space && is_forbidden(unit))
}

/// 全体が `*` の名前は空、`*.` で始まる名前はその後、他はそのまま。
fn after_wildcard(name: &[u16]) -> &[u16] {
    let star = u16::from(b'*');
    match name {
        [first] if *first == star => &[],
        [first, second, rest @ ..] if *first == star && *second == u16::from(b'.') => rest,
        _ => name,
    }
}

/// domain の種類の対象の名前を書くときの形: 引くときの形に加えて、空白が無く、部分と全体の長さが上限まで。
///
/// # 契約
/// - 拒む: 形が違えば偽 @test(labels_and_marks_are_checked)
fn domain_name_fits(name: &[u16]) -> bool {
    let rest = after_wildcard(name);
    domain_name_shaped(name) && !rest.contains(&u16::from(b' ')) && labels_fit(rest)
}

/// `名前@分野` の分野の形: 英数字と `-` と `_` と ASCII の外の字の、空でない部分を `.` で区切る。末尾の点は一つまで。
fn mail_domain_fits(domain: &[u16]) -> bool {
    let domain = without_dot(domain);
    labels_fit(domain) && domain.split(|&unit| unit == u16::from(b'.')).all(|label| {
        !label.is_empty()
            && label.iter().all(|&unit| unit >= 0x80 || u8::try_from(unit).is_ok_and(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_'))
    })
}

/// domain のパスワードと見えるパスワードの利用者の名前の形: 直した資格情報の名前、`分野\名前`、`名前@分野` (最後の `@` で分ける)、
/// どちらでもない名前。
///
/// # 契約
/// - 後: 形が合えば真 @test(sake::guests credstore::the_default_host_matches_windows) @test(user_names_need_both_sides)
fn password_user_fits(user: &[u16]) -> bool {
    let (slash, at, space) = (u16::from(b'\\'), u16::from(b'@'), u16::from(b' '));
    if unmarshal(user).credential.is_some() {
        return true;
    }
    let mut parts = user.split(|&unit| unit == slash);
    match (parts.next(), parts.next(), parts.next()) {
        (Some(domain), Some(name), None) => {
            labels_fit(domain) && !domain.contains(&space) && part_fits(domain) && name.len() <= MOST_NAME && part_fits(name)
        }
        (Some(_), None, None) => {
            let mut sides = user.rsplitn(2, |&unit| unit == at);
            match (sides.next(), sides.next()) {
                (Some(domain), Some(name)) => !name.is_empty() && mail_domain_fits(domain),
                _ => user.len() <= MOST_NAME && part_fits(user),
            }
        }
        _ => false,
    }
}

/// 対象の名前を調べて、置く形にする。`most` は長さの上限、`shaped` は domain の種類の名前の形の検査。
fn target_of(kind: Kind, name: Option<&[u16]>, most: usize, shaped: fn(&[u16]) -> bool) -> Result<Vec<u16>, Refusal> {
    let name = match name {
        Some(name) if !name.is_empty() => name,
        Some(_) | None => return Err(Refusal::Parameter),
    };
    if !kind.is_domain() {
        return if name.len() > MOST_TARGET { Err(Refusal::Bound) } else { Ok(name.to_vec()) };
    }
    if name.len() > most || !shaped(name) {
        return Err(Refusal::Parameter);
    }
    Ok(without_dot(name).to_vec())
}

/// `名前@分野` の形の利用者の名前は、末尾の点を除いて置く。
fn stored_user(user: Vec<u16>) -> Vec<u16> {
    let mail = user.contains(&u16::from(b'@')) && !user.contains(&u16::from(b'\\')) && unmarshal(&user).credential.is_none();
    if mail { without_dot(&user).to_vec() } else { user }
}

/// 種類ごとの利用者の名前の検査。
fn user_fits(kind: Kind, user: Option<&[u16]>) -> bool {
    match (kind, user) {
        (Kind::Generic | Kind::GenericCertificate, _) => true,
        (Kind::DomainPassword | Kind::DomainVisible, Some(user)) => password_user_fits(user),
        (Kind::DomainCertificate, Some(user)) => matches!(unmarshal(user).credential, Some(Credential::Cert(_))),
        (Kind::DomainPassword | Kind::DomainCertificate | Kind::DomainVisible, None) => false,
    }
}

/// 空でない文字列だけを持つ。長すぎれば断る。
fn text(value: Option<Vec<u16>>, most: usize) -> Result<Option<Vec<u16>>, Refusal> {
    match value {
        Some(value) if value.len() > most => Err(Refusal::Bound),
        Some(value) if value.is_empty() => Ok(None),
        Some(value) => Ok(Some(value)),
        None => Ok(None),
    }
}

/// 属性を調べて取り出す。
fn attributes(list: Vec<(Option<Vec<u16>>, u32, Vec<u8>)>) -> Result<Vec<Attribute>, Refusal> {
    if list.len() > MOST_ATTRIBUTES.try_into().map_or(usize::MAX, |most: usize| most) {
        return Err(Refusal::Parameter);
    }
    let mut held = Vec::with_capacity(list.len());
    for (keyword, flags, value) in list {
        let keyword = match keyword {
            Some(keyword) if !keyword.is_empty() && keyword.len() <= MOST_KEYWORD => keyword,
            Some(_) | None => return Err(Refusal::Parameter),
        };
        if value.len() > MOST_VALUE {
            return Err(Refusal::StubData);
        }
        held.push(Attribute { keyword, flags, value });
    }
    Ok(held)
}

/// 資格情報の置き場。
#[derive(Clone, Debug, Default, PartialEq, Eq, Save)]
pub struct Store {
    /// 書いた順の資格情報。
    #[save(1)]
    entries: Vec<Stored>,
}

impl Store {
    /// `kind` の場所の、名前 `name` の資格情報の位置。
    fn position(&self, kind: Kind, name: &[u16]) -> Option<usize> {
        let wanted = identity(kind, name);
        self.entries.iter().position(|entry| entry.kind.slot() == kind.slot() && identity(kind, &entry.target) == wanted)
    }

    /// `draft` を `write_flags` で、時刻 `now` に書く。
    ///
    /// # 契約
    /// - 拒む: 形の合わない中身は [`Refusal`]。何も変えない @test(a_refused_write_changes_nothing)
    /// - 後: 同じ種類と名前の資格情報を置き換え、一番新しくする。旗 1 は前の blob を残し、前の無いときは `NotFound` @test(every_written_credential_reads_back) @test(preserving_keeps_the_blob)
    pub fn write(&mut self, draft: Draft, write_flags: u32, now: u64) -> Result<(), Refusal> {
        if write_flags & !PRESERVE != 0 || draft.flags & !WRITABLE_FLAGS != 0 {
            return Err(Refusal::Parameter);
        }
        let kind = Kind::from_number(draft.kind).ok_or(Refusal::Parameter)?;
        let persist = Persist::from_number(draft.persist).ok_or(Refusal::Parameter)?;
        let target = target_of(kind, draft.target.as_deref(), MOST_TARGET, domain_name_fits)?;
        let comment = text(draft.comment, MOST_TEXT)?;
        let alias = text(draft.alias, MOST_TEXT)?;
        let user = text(draft.user, MOST_USER)?;
        if draft.blob.len() > MOST_BLOB {
            return Err(Refusal::StubData);
        }
        if kind.is_domain() && draft.blob.len() % 2 != 0 {
            return Err(Refusal::Parameter);
        }
        let attributes = attributes(draft.attributes)?;
        if !user_fits(kind, user.as_deref()) {
            return Err(Refusal::UserName);
        }
        // 証明書の資格情報の blob はカードの PIN で、書くときに証明書のカードを探す。sake の利用者の証明書の置き場には
        // カードの鍵を持つ証明書が無い。
        if kind == Kind::DomainCertificate && !draft.blob.is_empty() {
            return Err(Refusal::NoCertificate);
        }
        let previous = self.position(kind, &target);
        let preserve = write_flags & PRESERVE != 0;
        if preserve && !draft.blob.is_empty() {
            return Err(Refusal::Parameter);
        }
        let blob = if preserve {
            previous.and_then(|index| self.entries.get(index)).ok_or(Refusal::NotFound)?.blob.clone()
        } else {
            draft.blob
        };
        if let Some(index) = previous {
            self.entries.remove(index);
        }
        let user = user.map(|user| if matches!(kind, Kind::DomainPassword | Kind::DomainVisible) { stored_user(user) } else { user });
        self.entries.push(Stored { kind, persist, target, comment, written: now, blob, attributes, alias, user });
        Ok(())
    }

    /// CredRead と CredDelete の名前と旗を調べて、指す資格情報の位置を引く。
    fn named(&self, target: Option<&[u16]>, kind: u32, flags: u32) -> Result<usize, Refusal> {
        if flags & !NAMED_FLAGS != 0 {
            return Err(Refusal::Parameter);
        }
        let kind = Kind::from_number(kind).ok_or(Refusal::Parameter)?;
        let target = target_of(kind, target, MOST_ASKED, domain_name_shaped)?;
        self.position(kind, &target).filter(|&index| self.entries.get(index).is_some_and(|entry| entry.kind == kind)).ok_or(Refusal::NotFound)
    }

    /// CredRead。
    ///
    /// # 契約
    /// - 拒む: 旗と種類と名前の誤りは `Parameter`、長すぎる名前は `Bound`、無ければ `NotFound` @test(every_written_credential_reads_back)
    /// - 後: 名前の指す資格情報 @test(every_written_credential_reads_back)
    pub fn read(&self, target: Option<&[u16]>, kind: u32, flags: u32) -> Result<Found<'_>, Refusal> {
        let index = self.named(target, kind, flags)?;
        self.entries.get(index).map(|stored| Found { stored, flags: 0 }).ok_or(Refusal::NotFound)
    }

    /// CredDelete。
    ///
    /// # 契約
    /// - 拒む: [`Self::read`] と同じ。何も変えない @test(a_deleted_credential_is_gone)
    /// - 後: 名前の指す資格情報が無くなる @test(a_deleted_credential_is_gone)
    pub fn delete(&mut self, target: Option<&[u16]>, kind: u32, flags: u32) -> Result<(), Refusal> {
        let index = self.named(target, kind, flags)?;
        self.entries.remove(index);
        Ok(())
    }

    /// CredEnumerate。`filter` は名前か、末尾の `*` の前で始まる名前。
    ///
    /// 並びは、ログオンのあいだだけの資格情報を新しく書いた順、続けて残る資格情報を名前の順。
    ///
    /// # 契約
    /// - 拒む: 受けない旗は `Parameter`、全部を並べる旗と名前の絞り込みの組は `Flags`、一つも無ければ `NotFound` @test(enumeration_follows_the_filter)
    pub fn enumerate(&self, filter: Option<&[u16]>, flags: u32) -> Result<Vec<Found<'_>>, Refusal> {
        if flags & !ENUMERATE_ALL != 0 {
            return Err(Refusal::Parameter);
        }
        if flags & ENUMERATE_ALL != 0 && filter.is_some() {
            return Err(Refusal::Flags);
        }
        let filter = filter.map(fold);
        let fits = |entry: &&Stored| {
            let name = fold(&entry.target);
            filter.as_deref().is_none_or(|filter| match filter.strip_suffix(&[u16::from(b'*')]) {
                Some(prefix) => name.starts_with(prefix),
                None => name == filter,
            })
        };
        let session = self.entries.iter().rev().filter(|entry| entry.persist == Persist::Session).filter(fits);
        let mut kept: Vec<&Stored> = self.entries.iter().filter(|entry| entry.persist != Persist::Session).filter(fits).collect();
        kept.sort_by_key(|entry| (fold(&entry.target), entry.kind.number()));
        let found: Vec<Found<'_>> = session.chain(kept).map(|stored| Found { stored, flags: 0 }).collect();
        if found.is_empty() {
            return Err(Refusal::NotFound);
        }
        Ok(found)
    }

    /// CredReadDomainCredentials。`target` は TARGET_INFORMATION の TargetName。
    ///
    /// domain のパスワードと証明書のそれぞれで、名前が同じもの、最初の `.` の前が同じもの、末尾の合う `*.` の形 (長いものが先)、
    /// `*Session` の順に一つを選び、新しく書いた順に並べる。
    ///
    /// # 契約
    /// - 拒む: 受けない旗と名前の無い問いは `Parameter`、一つも無ければ `NotFound` @test(domain_reads_prefer_the_closest_name)
    pub fn domain(&self, target: Option<&[u16]>, flags: u32) -> Result<Vec<Found<'_>>, Refusal> {
        if flags & !CACHE_TARGET != 0 {
            return Err(Refusal::Parameter);
        }
        let asked = match target {
            Some(target) if !target.is_empty() => fold(without_dot(target)),
            Some(_) | None => return Err(Refusal::Parameter),
        };
        let dot = u16::from(b'.');
        let star_dot = [u16::from(b'*'), dot];
        if asked.first() == Some(&dot) || asked.starts_with(&star_dot) {
            return Err(Refusal::Parameter);
        }
        let first = asked.split(|&unit| unit == dot).next().map_or(asked.as_slice(), |head| head);
        let star: Vec<u16> = "*".encode_utf16().collect();
        let session: Vec<u16> = "*SESSION".encode_utf16().collect();
        // 大きいほど先に選ぶ。
        let rank = |entry: &Stored| -> Option<(u8, usize)> {
            let name = identity(entry.kind, &entry.target);
            if name == asked {
                Some((3, 0))
            } else if name == first {
                Some((2, 0))
            } else if let Some(suffix) = name.strip_prefix(star.as_slice())
                && suffix.first() == Some(&dot)
                && asked.ends_with(suffix)
            {
                Some((1, suffix.len()))
            } else if name == session {
                Some((0, 0))
            } else {
                None
            }
        };
        let mut chosen: Vec<(usize, u8, &Stored)> = Vec::new();
        for kind in [Kind::DomainPassword, Kind::DomainCertificate] {
            let best = self
                .entries
                .iter()
                .enumerate()
                .filter(|(_, entry)| entry.kind == kind)
                .filter_map(|(index, entry)| rank(entry).map(|rank| (rank, index, entry)))
                .max_by_key(|&(rank, _, _)| rank);
            chosen.extend(best.map(|((class, _), index, entry)| (index, class, entry)));
        }
        chosen.sort_by_key(|&(index, _, _)| core::cmp::Reverse(index));
        if chosen.is_empty() {
            return Err(Refusal::NotFound);
        }
        Ok(chosen
            .into_iter()
            .map(|(_, class, stored)| Found { stored, flags: if class <= 1 { WILDCARD_MATCH } else { 0 } })
            .collect())
    }
}
