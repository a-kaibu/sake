//! 名前と利用者と属性の形の検査。

use sake_kernel32_core::ctype::upper;
use sake_num::{Absent, OrAbsent};

use crate::marshal::{Credential, unmarshal};

use super::vault::{self, Key};
use super::{MOST_TARGET, MOST_LABEL, MOST_DOTTED, MOST_NAME, MOST_KEYWORD, MOST_VALUE, MOST_ATTRIBUTES, Attribute, Kind, Refusal};

/// 名前を大文字にした写し。
pub(super) fn fold(units: &[u16]) -> Vec<u16> {
    units.iter().map(|&unit| upper(unit)).collect()
}

/// domain の種類の名前の、末尾の一つの点を除いたもの。
pub(super) fn without_dot(name: &[u16]) -> &[u16] {
    name.strip_suffix(&[u16::from(b'.')]).absent(Absent::NotFound, name)
}

/// 利用者と domain の対象の名前に使えない字。
pub(super) fn is_forbidden(unit: u16) -> bool {
    unit < 0x20 || "\"*+,/:;<=>?[]|".encode_utf16().any(|forbidden| forbidden == unit)
}

/// 最後の `mark` の前と後。
fn cut_last(name: &[u16], mark: u16) -> Option<(&[u16], &[u16])> {
    let mut found = None;
    for (at, &unit) in name.iter().enumerate() {
        if unit == mark {
            found = Some(at);
        }
    }
    let at = found?;
    name.get(..at).zip(name.get(at.saturating_add(1)..))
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
    let mut label = 0_usize;
    for &unit in name {
        label = if unit == u16::from(b'.') { 0 } else { label.saturating_add(1) };
        if label > MOST_LABEL {
            return false;
        }
    }
    name.len() <= MOST_DOTTED
}

/// 最初の `mark` の前と後。
pub(super) fn cut(name: &[u16], mark: u16) -> Option<(&[u16], &[u16])> {
    for (at, &unit) in name.iter().enumerate() {
        if unit == mark {
            return name.get(..at).zip(name.get(at.saturating_add(1)..));
        }
    }
    None
}

/// リモート デスクトップの `TERMSRV/ホスト` は、ホストの形を調べる (大文字と小文字を区別しない)。
fn after_service(name: &[u16]) -> &[u16] {
    const SERVICE: &str = "TERMSRV/";
    match name.split_at_checked(SERVICE.len()) {
        Some((head, host)) if !host.is_empty() && fold(head).into_iter().eq(SERVICE.encode_utf16()) => host,
        Some(_) | None => name,
    }
}

/// domain の種類の対象の名前を引くときの形。`*` は全体か `*.` で始まる形か `*Session` だけで、`\` は端でない所に一つまで。
/// 空白は通す。`TERMSRV/` の後は [`after_service`] の形。
///
/// # 契約
/// - 拒む: 形が違えば偽 @test(domain_names_hold_their_shape)
pub(super) fn domain_name_shaped(name: &[u16]) -> bool {
    let (slash, space) = (u16::from(b'\\'), u16::from(b' '));
    if fold(name) == "*SESSION".encode_utf16().collect::<Vec<u16>>() {
        return true;
    }
    let rest = after_wildcard(after_service(name));
    let parts_fit = match cut(rest, slash) {
        Some((head, tail)) => !head.is_empty() && !tail.is_empty() && !tail.contains(&slash),
        None => true,
    };
    parts_fit && !rest.iter().any(|&unit| unit != space && is_forbidden(unit))
}

/// 全体が `*` の名前は空、`*.` で始まる名前はその後、他はそのまま。
fn after_wildcard(name: &[u16]) -> &[u16] {
    let star = u16::from(b'*');
    if name == [star] {
        return &[];
    }
    name.strip_prefix(&[star, u16::from(b'.')]).absent(Absent::NotFound, name)
}

/// domain の種類の対象の名前を書くときの形: 引くときの形に加えて、空白が無く、部分と全体の長さが上限まで。
///
/// # 契約
/// - 拒む: 形が違えば偽 @test(labels_and_marks_are_checked)
pub(super) fn domain_name_fits(name: &[u16]) -> bool {
    let rest = after_wildcard(after_service(name));
    domain_name_shaped(name) && !rest.contains(&u16::from(b' ')) && labels_fit(rest)
}

/// 分野の部分に書ける字。
fn is_label_unit(unit: u16) -> bool {
    unit >= 0x80 || u8::try_from(unit).is_ok_and(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_')
}

/// `名前@分野` の分野の形: 英数字と `-` と `_` と ASCII の外の字の、空でない部分を `.` で区切る。末尾の点は一つまで。
fn mail_domain_fits(domain: &[u16]) -> bool {
    let domain = without_dot(domain);
    let dot = u16::from(b'.');
    let mut label = 0_usize;
    for &unit in domain {
        if unit == dot {
            if label == 0 {
                return false;
            }
            label = 0;
        } else if is_label_unit(unit) {
            label = label.saturating_add(1);
        } else {
            return false;
        }
    }
    label != 0 && labels_fit(domain)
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
    if let Some((domain, name)) = cut(user, slash) {
        return !name.contains(&slash) && labels_fit(domain) && !domain.contains(&space) && part_fits(domain) && name.len() <= MOST_NAME && part_fits(name);
    }
    match cut_last(user, at) {
        Some((name, domain)) => !name.is_empty() && mail_domain_fits(domain),
        None => user.len() <= MOST_NAME && part_fits(user),
    }
}

/// 対象の名前を調べて、置く形にする。`most` は長さの上限、`shaped` は domain の種類の名前の形の検査。
///
/// `名前空間:属性=名前` の名前は鍵の名前で形を調べる。種類の名前空間と属性 `target` を書いた名前は名前だけで置き、
/// ほかは属性の名前を小文字にした形で置く (guest/credorder.golden の same.case)。
pub(super) fn target_of(kind: Kind, name: Option<&[u16]>, most: usize, shaped: fn(&[u16]) -> bool) -> Result<Vec<u16>, Refusal> {
    let name = match name {
        Some(name) if !name.is_empty() => name,
        Some(_) | None => return Err(Refusal::Parameter),
    };
    let key = Key::parse(kind, name).ok_or(Refusal::Parameter)?;
    let prefixed = vault::explicit(name).is_some();
    let inner = if prefixed { key.name.as_slice() } else { name };
    if !kind.is_domain() {
        if name.len() > MOST_TARGET {
            return Err(Refusal::Bound);
        }
    } else if inner.len() > most || !shaped(inner) {
        return Err(Refusal::Parameter);
    }
    let inner = if kind.is_domain() { without_dot(inner) } else { inner };
    if !prefixed {
        return Ok(inner.to_vec());
    }
    let key = Key { name: inner.to_vec(), ..key };
    let bare = key.namespace == vault::namespace_of(kind).encode_utf16().collect::<Vec<u16>>() && key.attribute == 0 && vault::explicit(&key.name).is_none();
    Ok(if bare { key.name } else { key.full() })
}

/// 置く利用者の名前。分野 (`分野\名前` の `\` の前と、`名前@分野` の `@` の後) の末尾の一つの点は除く。
///
/// # 契約
/// - 後: 分野の末尾の点だけが一つ減る @test(stored_users_lose_the_domain_dot) @test(sake::guests credstore::the_default_host_matches_windows)
pub(super) fn stored_user(user: Vec<u16>) -> Vec<u16> {
    if unmarshal(&user).credential.is_some() {
        return user;
    }
    let slash = u16::from(b'\\');
    if let Some((domain, name)) = cut(&user, slash) {
        return [without_dot(domain), &[slash], name].concat();
    }
    if user.contains(&u16::from(b'@')) { without_dot(&user).to_vec() } else { user }
}

/// 種類ごとの利用者の名前の検査。
pub(super) fn user_fits(kind: Kind, user: Option<&[u16]>) -> bool {
    match (kind, user) {
        (Kind::Generic | Kind::GenericCertificate, _) => true,
        (Kind::DomainPassword | Kind::DomainVisible, Some(user)) => password_user_fits(user),
        (Kind::DomainCertificate, Some(user)) => matches!(unmarshal(user).credential, Some(Credential::Cert(_))),
        (Kind::DomainPassword | Kind::DomainCertificate | Kind::DomainVisible, None) => false,
    }
}

/// 空でない文字列だけを持つ。長すぎれば断る。
pub(super) fn text(value: Option<Vec<u16>>, most: usize) -> Result<Option<Vec<u16>>, Refusal> {
    match value {
        Some(value) if value.len() > most => Err(Refusal::Bound),
        Some(value) if value.is_empty() => Ok(None),
        Some(value) => Ok(Some(value)),
        None => Ok(None),
    }
}

/// 属性を調べて取り出す。
pub(super) fn attributes(list: Vec<(Option<Vec<u16>>, u32, Vec<u8>)>) -> Result<Vec<Attribute>, Refusal> {
    if !u32::try_from(list.len()).is_ok_and(|count| count <= MOST_ATTRIBUTES) {
        return Err(Refusal::Parameter);
    }
    let mut held = Vec::with_capacity(list.len());
    for (keyword, flags, value) in list {
        let keyword = match keyword {
            Some(keyword) if !keyword.is_empty() && keyword.len() <= MOST_KEYWORD => keyword,
            Some(_) | None => return Err(Refusal::Parameter),
        };
        if value.len() > MOST_VALUE {
            return Err(Refusal::TooLarge);
        }
        held.push(Attribute { keyword, flags, value });
    }
    Ok(held)
}

/// 絞り込み `filter` (大文字にした、名前か末尾が `*` の前置き) に名前が合うか。
pub(super) fn listed_by(filter: Option<&[u16]>, target: &[u16]) -> bool {
    let Some(filter) = filter else {
        return true;
    };
    let name = fold(target);
    match filter.strip_suffix(&[u16::from(b'*')]) {
        Some(prefix) => name.starts_with(prefix),
        None => name == filter,
    }
}
