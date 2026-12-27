//! DNS の名前の比べ方 (`DnsNameCompare`) と確かめ方 (`DnsValidateName_W`)。
//!
//! 全て Windows 実機 (guest/dnsname.golden・guest/dnsmore.golden・guest/dnslike.golden) で測った。
//! - 比べ方は大文字と小文字を区別しない。長さが一つ違うときは、長い方の終わりの `.` を一つだけ除いて比べる (`a` と `a.`、`a.` と `a..` は
//!   同じ)。ASCII でない字は並べ方の重みで比べ、`^` と U+02C6 も同じになる。写しで同じになる字の組だけを答える。
//! - 確かめ方は、長さ、名札、字の順に見る。長さは UTF-8 のバイトで数え、終わりの `.` を除いて 253 まで、名札は 63 まで。

use sake_num::{Absent, OrAbsent as _};

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

/// 名前の長さの上限 (UTF-8 のバイト、終わりの `.` を除く)。
const NAME_MOST: usize = 253;

/// 名札の長さの上限 (UTF-8 のバイト)。
const LABEL_MOST: usize = 63;

/// 名札の区切り。
const DOT: u16 = 0x2E;

/// `*`。
const STAR: u16 = 0x2A;

/// `_`。
const UNDERSCORE: u16 = 0x5F;

/// `-`。
const HYPHEN: u16 = 0x2D;

/// 名前を確かめた答え。強い (後の) ものほど先に答える。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Status {
    /// ERROR_SUCCESS。
    Valid,
    /// DNS_ERROR_NON_RFC_NAME: `_` を含む。
    NonRfc,
    /// DNS_ERROR_INVALID_NAME_CHAR: 使えない字を含む。
    BadUnit,
    /// DNS_ERROR_NUMERIC_NAME: 最後の名札が数字だけ。
    Numeric,
    /// ERROR_INVALID_NAME: 長さか名札の形が違う。
    BadName,
}

impl Status {
    /// Windows のエラーの番号。
    ///
    /// # 契約
    /// - 後: 列挙子の番号 @test(names_match_the_windows_grid)
    #[must_use]
    pub const fn code(self) -> u32 {
        match self {
            Status::Valid => 0,
            Status::NonRfc => 9556,
            Status::BadUnit => 9560,
            Status::Numeric => 9561,
            Status::BadName => 123,
        }
    }
}

/// 一つの単位 `unit` の、名札の字としての答え。
///
/// # 契約
/// - 後: 英数字と `-` と 0x80 以上の字は `Valid`、`_` は `NonRfc`、他は `BadUnit` @kani(dns_unit_rules) @test(names_match_the_windows_grid)
const fn unit_status(unit: u16) -> Status {
    match unit {
        0x30..=0x39 | 0x41..=0x5A | 0x61..=0x7A | HYPHEN | 0x80.. => Status::Valid,
        UNDERSCORE => Status::NonRfc,
        _ => Status::BadUnit,
    }
}

/// 名札 `label` の字の答え。
///
/// # 契約
/// - 後: 最も強い [`unit_status`]。空なら `Valid` @test(names_match_the_windows_grid)
fn label_status(label: &[u16]) -> Status {
    let mut worst = Status::Valid;
    for unit in label {
        worst = worst.max(unit_status(*unit));
    }
    worst
}

/// 名札か名前 `units` の UTF-8 のバイト数。
///
/// # 契約
/// - 後: 組にならないサロゲートを 3 バイトと数えた長さ @test(names_match_the_windows_grid)
fn utf8_len(units: &[u16]) -> usize {
    let mut total = 0usize;
    let mut high = false;
    for unit in units {
        total = total.saturating_add(match *unit {
            0..=0x7F => 1,
            0x80..=0x7FF => 2,
            // 上位のサロゲートの後の下位は、二つ合わせて 4 バイト (上位で 3 を数えた)。
            0xDC00..=0xDFFF if high => 1,
            _ => 3,
        });
        high = matches!(*unit, 0xD800..=0xDBFF);
    }
    total
}

/// 終わりの `.` を一つ除いた名前。
///
/// # 契約
/// - 後: `.` で終わればその前、他はそのまま @kani(dns_compare_rules)
fn without_dot(name: &[u16]) -> &[u16] {
    name.strip_suffix(&[DOT]).absent(Absent::NotFound, name)
}

/// 書式 `format` (DNS_NAME_FORMAT) で確かめた名前 `name` の答え。
///
/// # 契約
/// - 拒む: 0 から 6 の他の書式は `None`
/// - 後: 名前 (0・2) は全ての字、名札 (1・3) は `.` の無い名前、ワイルドカード (4) は最初の名札が `*` の名前、SRV (5) は `_` で始まり、名札ごとに先頭の `_` を一つ許す名前、最上位の名札 (6) は最後の名札が数字だけでない名前 @test(names_match_the_windows_grid)
#[must_use]
pub fn validated(name: &[u16], format: u32) -> Option<Status> {
    let inner = without_dot(name);
    let first = name.first().copied();
    let label_only = match format {
        1 | 3 => true,
        0 | 2 | 4 | 5 => false,
        6 => return Some(top_status(inner)),
        _ => return None,
    };
    if !well_formed(name, inner) || (label_only && name.contains(&DOT)) || (format == 4 && first != Some(STAR)) || (format == 5 && first != Some(UNDERSCORE)) {
        return Some(Status::BadName);
    }
    let mut worst = Status::Valid;
    let mut leading = format == 4;
    for label in inner.split(|unit| *unit == DOT) {
        let checked = if format == 5 { service_label(label) } else { label };
        if !(leading && label == [STAR]) {
            worst = worst.max(label_status(checked));
        }
        leading = false;
    }
    Some(worst)
}

/// `DnsValidateName_A` と `_UTF8` の答え。ASCII でない字は `_` と同じ扱いになる (最上位の名札の書式 6 は除く)。
///
/// # 契約
/// - 拒む: [`validated`] と同じ
/// - 後: [`validated`] が `Valid` で、ASCII でない字があれば `NonRfc`、他はそのまま @test(narrow_names_mark_non_ascii) @test(sake::guests dnsrecords::the_default_host_matches_windows)
#[must_use]
pub fn validated_narrow(name: &[u16], format: u32) -> Option<Status> {
    let status = validated(name, format)?;
    let marked = status == Status::Valid && format != 6 && name.iter().any(|unit| *unit >= 0x80);
    Some(if marked { Status::NonRfc } else { status })
}

/// SRV の名札の、字を確かめる部分。
///
/// # 契約
/// - 後: 後に字の続く先頭の `_` を一つ除いたもの @test(names_match_the_windows_grid)
fn service_label(label: &[u16]) -> &[u16] {
    match label.strip_prefix(&[UNDERSCORE]) {
        Some(rest) if !rest.is_empty() => rest,
        Some(_) | None => label,
    }
}

/// 長さと名札の形が正しいか。`inner` は終わりの `.` を除いた `name`。
///
/// # 契約
/// - 後: 空でなく、253 バイトまでで、名札が全て 1 から 63 バイトなら真。`.` だけの名前 (根) も真 @test(names_match_the_windows_grid)
fn well_formed(name: &[u16], inner: &[u16]) -> bool {
    if name == [DOT] {
        return true;
    }
    if utf8_len(inner) > NAME_MOST {
        return false;
    }
    for label in inner.split(|unit| *unit == DOT) {
        if label.is_empty() || utf8_len(label) > LABEL_MOST {
            return false;
        }
    }
    true
}

/// 最上位の名札の書式の答え。`inner` は終わりの `.` を除いた名前。
///
/// # 契約
/// - 後: `.` の後の最後の名札が一つ以上の数字だけなら `Numeric`、他は `Valid` (形は確かめない) @test(names_match_the_windows_grid)
fn top_status(inner: &[u16]) -> Status {
    let mut digits = 0usize;
    for unit in inner.iter().rev() {
        match *unit {
            0x30..=0x39 => digits = digits.saturating_add(1),
            DOT if digits != 0 => return Status::Numeric,
            _ => return Status::Valid,
        }
    }
    Status::Valid
}

/// 名前 `left` と `right` が同じか。
///
/// # 契約
/// - 拒む: 写しで同じにならず、ASCII でない字を持つ名前は `None` (並べ方の重みで比べる)
/// - 後: 大文字の写し `upper` が同じなら真。長さが一つ違えば、長い方の終わりの `.` を除いて比べる @kani(dns_compare_rules) @test(comparing_agrees_with_a_model)
#[must_use]
pub fn same_name(left: &[u16], right: &[u16], upper: impl Fn(u16) -> u16) -> Option<bool> {
    let (long, short) = if left.len() > right.len() { (left, right) } else { (right, left) };
    let long = if long.len().checked_sub(short.len()) == Some(1) { without_dot(long) } else { long };
    let mut same = long.len() == short.len();
    let mut plain = true;
    for (one, other) in long.iter().zip(short) {
        same &= upper(*one) == upper(*other);
    }
    for unit in long.iter().chain(short) {
        plain &= *unit < 0x80;
    }
    if same || plain { Some(same) } else { None }
}
