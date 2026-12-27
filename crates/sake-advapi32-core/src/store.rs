//! 資格情報の置き場 (CredWrite・CredRead・CredDelete・CredEnumerate・CredReadDomainCredentials)。
//!
//! 置き場はログオンのあいだの資格情報を、書いた順に持つ。名前の照合は大文字と小文字を区別しない。名前は [`vault::Key`] に分けて
//! 照らす。答えの出所は guest/credstore.golden と guest/credorder.golden (Windows 実機)。

mod domain;
pub mod image;
pub mod header;
mod kind;
mod names;
mod record;
#[cfg(test)]
mod tests;
pub mod vault;

use sake_save::Save;

pub use self::kind::{Kind, Persist};
pub use self::record::{Attribute, Draft, Found, Named, Refusal, Stored};

use self::names::{attributes, domain_name_fits, domain_name_shaped, fold, listed_by, stored_user, target_of, text, user_fits};
use self::vault::Key;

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

/// 資格情報の置き場。
#[derive(Clone, Debug, Default, PartialEq, Eq, Save)]
pub struct Store {
    /// 書いた順の資格情報。
    entries: Vec<Stored>,
}

impl Store {
    /// `kind` の場所の、名前 `name` の鍵の資格情報の位置。
    fn position(&self, kind: Kind, name: &[u16]) -> Option<usize> {
        let wanted = Key::stored(kind, name);
        self.entries.iter().position(|entry| entry.kind.slot() == kind.slot() && entry.key().same(&wanted))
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
        // 属性 `name` の名前は書けない (引くことはできる)。
        if vault::explicit(&target).is_some_and(|key| key.attribute == vault::NAME_ATTRIBUTE) {
            return Err(Refusal::Parameter);
        }
        let comment = text(draft.comment, MOST_TEXT)?;
        let alias = text(draft.alias, MOST_TEXT)?;
        let user = text(draft.user, MOST_USER)?;
        if draft.blob.len() > MOST_BLOB {
            return Err(Refusal::TooLarge);
        }
        if kind.is_domain() && !draft.blob.len().is_multiple_of(2) {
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
    fn named(&self, Named { target: asked, kind, flags }: Named<'_>) -> Result<usize, Refusal> {
        if flags & !NAMED_FLAGS != 0 {
            return Err(Refusal::Parameter);
        }
        let kind = Kind::from_number(kind).ok_or(Refusal::Parameter)?;
        let target = target_of(kind, asked, MOST_ASKED, domain_name_shaped)?;
        self.position(kind, &target).filter(|&index| self.entries.get(index).is_some_and(|entry| entry.kind == kind)).ok_or(Refusal::NotFound)
    }

    /// CredRead。
    ///
    /// # 契約
    /// - 拒む: 旗と種類と名前の誤りは `Parameter`、長すぎる名前は `Bound`、無ければ `NotFound` @test(every_written_credential_reads_back)
    /// - 後: 名前の指す資格情報 @test(every_written_credential_reads_back)
    pub fn read(&self, asked: Named<'_>) -> Result<Found<'_>, Refusal> {
        let index = self.named(asked)?;
        let stored = self.entries.get(index).ok_or(Refusal::NotFound)?;
        // 前置きを付けて引くと、前置きを付けた形で返す。
        let target = if asked.target.is_some_and(|target| vault::explicit(target).is_some()) { stored.key().full() } else { stored.target.clone() };
        Ok(Found { stored, target, flags: 0 })
    }

    /// CredDelete。
    ///
    /// # 契約
    /// - 拒む: [`Self::read`] と同じ。何も変えない @test(a_deleted_credential_is_gone)
    /// - 後: 名前の指す資格情報が無くなる @test(a_deleted_credential_is_gone)
    pub fn delete(&mut self, asked: Named<'_>) -> Result<(), Refusal> {
        let index = self.named(asked)?;
        self.entries.remove(index);
        Ok(())
    }

    /// CredEnumerate。`filter` は名前か、末尾の `*` の前で始まる名前。
    ///
    /// 並びは、ログオンのあいだだけの資格情報を新しく書いた順、続けて LOCAL_MACHINE の資格情報、ENTERPRISE の資格情報。残る二つの中は
    /// 置き場のファイル名の順 ([`Key::file_name`])。全部を並べる旗が無ければ、種類の名前空間と属性 `target` の鍵だけを並べる。
    ///
    /// # 契約
    /// - 拒む: 受けない旗は `Parameter`、全部を並べる旗と名前の絞り込みの組は `Flags`、一つも無ければ `NotFound` @test(enumeration_follows_the_filter) @test(local_credentials_are_listed_before_roaming_ones) @test(sake::guests credorder::the_default_host_matches_windows)
    pub fn enumerate(&self, filter: Option<&[u16]>, flags: u32) -> Result<Vec<Found<'_>>, Refusal> {
        if flags & !ENUMERATE_ALL != 0 {
            return Err(Refusal::Parameter);
        }
        if flags & ENUMERATE_ALL != 0 && filter.is_some() {
            return Err(Refusal::Flags);
        }
        let all = flags & ENUMERATE_ALL != 0;
        let filter = filter.map(fold);
        let mut found: Vec<Found<'_>> = Vec::new();
        let mut kept: Vec<&Stored> = Vec::new();
        for entry in self.entries.iter().rev() {
            if !(all || entry.key().is_default(entry.kind)) || !listed_by(filter.as_deref(), &entry.listed_name(all)) {
                continue;
            }
            if entry.persist == Persist::Session {
                found.push(Found { stored: entry, target: entry.listed_name(all), flags: 0 });
            } else {
                kept.push(entry);
            }
        }
        kept.sort_by_cached_key(|entry| (entry.persist == Persist::Enterprise, entry.key().file_name(entry.kind)));
        for stored in kept {
            found.push(Found { stored, target: stored.listed_name(all), flags: 0 });
        }
        if found.is_empty() {
            return Err(Refusal::NotFound);
        }
        Ok(found)
    }
}
