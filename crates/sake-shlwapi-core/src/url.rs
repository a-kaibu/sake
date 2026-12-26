//! URL の関数の規則 (純な関数)。文字は UTF-16 の単位で、A の関数は既定の ANSI コードページから変えて同じ規則を通す。
//!
//! 位置は全て単位の列の中の番号で、答えの列は [`Span`] (元の列の範囲) か、元の列と足す字から作る。

use core::num::TryFromIntError;
use sake_num::{Absent, OrAbsent};

/// 列の範囲 (`from` から `to` の前まで)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Span {
    /// 初めの位置。
    pub from: usize,
    /// 終わりの次の位置。
    pub to: usize,
}

impl Span {
    /// 列 `text` の中の、この範囲の単位 (列の外なら空)。
    #[must_use]
    pub fn of(self, text: &[u16]) -> &[u16] {
        text.get(self.from..self.to).absent_default(Absent::PastEnd)
    }
}

/// UrlGetPart の部分。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    /// URL_PART_SCHEME。
    Scheme,
    /// URL_PART_HOSTNAME。
    Host,
    /// URL_PART_USERNAME。
    User,
    /// URL_PART_PASSWORD。
    Password,
    /// URL_PART_PORT。
    Port,
    /// URL_PART_QUERY。
    Query,
}

/// 部分が無い理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// 宛先を持たない URL (E_FAIL)。
    Fail,
    /// 宛先にその部分が無い (E_INVALIDARG)。
    Absent,
}

/// スキームの種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// file。宛先はサーバーの名前だけ。
    File,
    /// 宛先に名前・合言葉・番号を持つスキーム。
    Hosted,
    /// 続きの全てが一つの値で、問い合わせを持たないスキーム。
    Opaque,
    /// 他。
    Other,
}

/// UrlApplyScheme の答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Applied {
    /// 付けない (S_FALSE)。
    Kept,
    /// `scheme` を前に付け、元の列の `skip` から後ろを続ける。
    Prefixed {
        /// 付ける列。
        scheme: &'static str,
        /// 飛ばす単位の数。
        skip: usize,
    },
    /// 元の列の `skip` から後ろのファイルの名前を file の URL にする。
    File {
        /// 飛ばす単位の数。
        skip: usize,
    },
}

/// ファイルの名前の一文字の書き方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Spelled {
    /// 書かない。
    Dropped,
    /// そのまま (`\` は `/` にしたもの)。
    Plain(u16),
    /// `%` と 16 進二桁。
    Percent(u8),
}

/// `:`。
const COLON: u16 = 0x3A;
/// `/`。
const SLASH: u16 = 0x2F;
/// `\`。
const BACK: u16 = 0x5C;
/// `?`。
const QUESTION: u16 = 0x3F;
/// `#`。
const SHARP: u16 = 0x23;
/// `@`。
const AT: u16 = 0x40;
/// `.`。
const DOT: u16 = 0x2E;
/// `|`。
const BAR: u16 = 0x7C;
/// ファイルの名前から除く要素の始め (U+0008 と `|`)。
const MARKED: [u16; 2] = [0x08, BAR];
/// URL_APPLY_DEFAULT。
const DEFAULT: u32 = 1;
/// URL_APPLY_GUESSSCHEME。
const GUESS_SCHEME: u32 = 2;
/// URL_APPLY_GUESSFILE。
const GUESS_FILE: u32 = 4;
/// URL_APPLY_FORCEAPPLY。
const FORCE: u32 = 8;

/// 区切りの `/` か `\` か。
///
/// # 契約
/// - 後: 二つのどちらかなら真 @kani(url_units)
///
/// 篩型で絞らない: 単位はどの値でも (比べるだけ)
#[must_use]
pub const fn is_slash(unit: u16) -> bool {
    unit == SLASH || unit == BACK
}

/// スキームに使える文字 (英数字と `+`・`-`・`.`) か。
///
/// # 契約
/// - 後: ASCII の英数字と三つの記号なら真 @kani(url_units) @test(sake win::shlwapi::url::tests::the_rules_match_the_windows_characters)
///
/// 篩型で絞らない: 単位はどの値でも (比べるだけ)
#[must_use]
pub const fn in_scheme(unit: u16) -> bool {
    matches!(unit, 0x2B | 0x2D | 0x2E | 0x30..=0x39 | 0x41..=0x5A | 0x61..=0x7A)
}

/// ドライブの文字 (ASCII と U+00C0 から U+00FF の英字) か。
///
/// # 契約
/// - 後: 英字なら真 (U+00D7 と U+00F7 は記号) @kani(url_units) @test(sake win::shlwapi::url::tests::the_rules_match_the_windows_characters)
///
/// 篩型で絞らない: 単位はどの値でも (比べるだけ)
#[must_use]
pub const fn is_drive_letter(unit: u16) -> bool {
    matches!(unit, 0x41..=0x5A | 0x61..=0x7A | 0xC0..=0xD6 | 0xD8..=0xF6 | 0xF8..=0xFF)
}

/// ファイルの名前の文字 `unit` の書き方。
///
/// # 契約
/// - 後: タブと改行は書かず、`\` は `/`、他の制御文字・空白・`"#%&<>?[]^`{|}`・U+007F から U+00FF は `%` と 16 進、他はそのまま @kani(url_units) @test(sake win::shlwapi::url::tests::the_rules_match_the_windows_characters)
///
/// 篩型で絞らない: 単位はどの値でも (比べるだけ)
#[must_use]
pub const fn spelled(unit: u16) -> Spelled {
    let [byte, _] = unit.to_le_bytes();
    match unit {
        0x09 | 0x0A | 0x0D => Spelled::Dropped,
        BACK => Spelled::Plain(SLASH),
        0x00..=0x20 | 0x22 | 0x23 | 0x25 | 0x26 | 0x3C | 0x3E | 0x3F | 0x5B | 0x5D | 0x5E | 0x60 | 0x7B..=0x7D | 0x7F..=0xFF => Spelled::Percent(byte),
        _ => Spelled::Plain(unit),
    }
}

/// `text` の `at` 番目の単位。
///
/// # 契約
/// - 拒む: 列の外は `None`
/// - 後: その単位 @kani(url_scheme_ends)
///
/// 篩型で絞らない: 位置はどの値でも (列の外なら `None`)
fn unit_at(text: &[u16], at: usize) -> Option<u16> {
    text.get(at).copied()
}

/// `text` の `from` から `to` の前までで、初めて `wanted` を満たす位置 (無ければ `to`)。
///
/// # 契約
/// - 後: `from` 以上 `to` 以下 (`from` が `to` より後ろなら `to`) で、その前に満たす単位は無い @kani(url_part_spans)
///
/// 篩型で絞らない: 位置はどの値でも (列の外は満たさない)
fn find(text: &[u16], from: usize, to: usize, wanted: fn(u16) -> bool) -> usize {
    let mut at = from;
    while at < to {
        if unit_at(text, at).is_some_and(wanted) {
            return at;
        }
        at = at.saturating_add(1);
    }
    to
}

/// スキームの長さ (`:` の位置)。
///
/// # 契約
/// - 拒む: 初めの `:` の前が 2 字より短いか、[`in_scheme`] でない文字を含めば `None`
/// - 後: 初めの `:` の位置 @kani(url_scheme_ends) @test(sake win::shlwapi::url::tests::the_url_rules_match_the_windows_grid)
///
/// 篩型で絞らない: 列はどの長さでも (読むだけ)
#[must_use]
pub fn scheme_end(url: &[u16]) -> Option<usize> {
    let end = find(url, 0, url.len(), |unit| !in_scheme(unit));
    (end >= 2 && unit_at(url, end) == Some(COLON)).then_some(end)
}

/// 列 `text` が、大小を区別せずに ASCII の列 `word` で始まるか。
///
/// # 契約
/// - 後: 初めの `word` の長さの単位が、ASCII の大小の他は同じなら真 @kani(url_words)
///
/// 篩型で絞らない: 列はどの長さでも (読むだけ)
#[must_use]
pub fn starts_with(text: &[u16], word: &str) -> bool {
    let bytes = word.as_bytes();
    let mut at = 0usize;
    while let Some(&byte) = bytes.get(at) {
        let same = unit_at(text, at).and_then(|unit| u8::try_from(unit).ok()).is_some_and(|unit| unit.eq_ignore_ascii_case(&byte));
        if !same {
            return false;
        }
        at = at.saturating_add(1);
    }
    true
}

/// スキームの列 `scheme` の種類。
///
/// # 契約
/// - 後: 大小を区別せず、名前の表の種類 @test(sake win::shlwapi::url::tests::the_url_rules_match_the_windows_grid) @test(sake win::shlwapi::url::tests::the_rules_match_the_windows_characters)
///
/// 篩型で絞らない: 列はどの長さでも (読むだけ)
#[must_use]
pub fn kind_of(scheme: &[u16]) -> Kind {
    let is = |word: &str| scheme.len() == word.len() && starts_with(scheme, word);
    if is("file") {
        Kind::File
    } else if ["ftp", "gopher", "http", "https", "news", "nntp", "snews", "telnet"].into_iter().any(is) {
        Kind::Hosted
    } else if ["about", "javascript", "knownfolder", "mailto", "shell", "vbscript"].into_iter().any(is) {
        Kind::Opaque
    } else {
        Kind::Other
    }
}

/// `at` の位置から、ドライブの文字と `:`、または区切りの他の文字と `|` が並ぶか。
///
/// # 契約
/// - 後: 次が `|` なら区切りの他のどの文字でも真 (guest/urlchars.h の `file-bar`・`unc-bar`)、次が `:` なら [`is_drive_letter`] のとき真 @kani(url_drives) @test(sake win::shlwapi::url::tests::the_rules_match_the_windows_characters)
///
/// 篩型で絞らない: 位置はどの値でも (列の外なら偽)
#[must_use]
pub fn is_drive(text: &[u16], at: usize) -> bool {
    let Some(unit) = unit_at(text, at) else { return false };
    match unit_at(text, at.saturating_add(1)) {
        Some(BAR) => !is_slash(unit),
        Some(COLON) => is_drive_letter(unit),
        _ => false,
    }
}

/// 宛先の、名前の後ろの番号の前の `:` の位置 (無ければ `to`)。`[` で始まる名前は、`]` の前の `:` を名前に含む。
///
/// # 契約
/// - 後: `from` 以上 `to` 以下の位置 @kani(url_part_spans)
///
/// 篩型で絞らない: 位置はどの値でも (列の外は満たさない)
fn name_end(url: &[u16], from: usize, to: usize) -> usize {
    let closed = if unit_at(url, from) == Some(b'['.into()) { find(url, from, to, |unit| unit == b']'.into()) } else { to };
    find(url, if closed == to { from } else { closed }, to, |unit| unit == COLON)
}

/// URL `url` の部分 `part` の範囲。
///
/// # 契約
/// - 拒む: 宛先の無い URL の宛先の部分は `Fail`、宛先に無い名前・合言葉・番号は `Absent`
/// - 後: 列の中の範囲。SCHEME と QUERY は無ければ空。QUERY は初めの `?` の後ろで、初めの `#` がその後ろにあればその前まで。スキームのすぐ後が `#` なら (file の他は) 空 @test(sake win::shlwapi::url::tests::the_url_rules_match_the_windows_grid)
///
/// 篩型で絞らない: 列はどの長さでも (読むだけ)
pub fn part(url: &[u16], part: Part) -> Result<Span, Refusal> {
    let len = url.len();
    let scheme = scheme_end(url);
    let kind = scheme.map(|end| kind_of(url.get(..end).absent_default(Absent::PastEnd)));
    match part {
        Part::Scheme => {
            let end = scheme.absent(Absent::NotFound, 0);
            Ok(Span { from: 0, to: end })
        }
        Part::Query => {
            let rest = scheme.map(|end| end.saturating_add(1)).absent(Absent::NotFound, 0);
            let marked = kind != Some(Kind::File) && unit_at(url, rest) == Some(SHARP);
            let asks = !marked && kind != Some(Kind::Opaque);
            let mark = if asks { find(url, 0, len, |unit| unit == QUESTION) } else { len };
            let from = mark.saturating_add(1).min(len);
            let sharp = find(url, 0, len, |unit| unit == SHARP);
            Ok(Span { from, to: if sharp < from { len } else { sharp } })
        }
        Part::Host | Part::User | Part::Password | Part::Port => {
            let (Some(end), Some(kind)) = (scheme, kind) else { return Err(Refusal::Fail) };
            authority(url, end.saturating_add(1), kind, part)
        }
    }
}

/// 種類 `kind` のスキームの後ろ `from` からの、宛先の部分 `part` の範囲。
///
/// # 契約
/// - 拒む: [`part`] の拒むもの
/// - 後: 列の中の範囲で、file の他の宛先の部分は区切りを含まない @kani(url_part_spans) @test(sake win::shlwapi::url::tests::the_url_rules_match_the_windows_grid)
///
/// 篩型で絞らない: 位置はどの値でも (列の外なら宛先が無い)
pub fn authority(url: &[u16], from: usize, kind: Kind, part: Part) -> Result<Span, Refusal> {
    let len = url.len();
    let second = from.saturating_add(1);
    let slashes = unit_at(url, from).is_some_and(is_slash) && unit_at(url, second).is_some_and(is_slash);
    let start = second.saturating_add(1);
    match kind {
        Kind::Opaque | Kind::Other => Err(Refusal::Fail),
        Kind::File if part != Part::Host => Err(Refusal::Fail),
        Kind::File => {
            let named = slashes && !is_drive(url, start);
            let from = if named { start } else { len };
            Ok(Span { from, to: find(url, from, len, |unit| is_slash(unit) || unit == QUESTION) })
        }
        Kind::Hosted if !slashes => Err(Refusal::Fail),
        Kind::Hosted => {
            let end = find(url, start, len, |unit| is_slash(unit) || unit == QUESTION || unit == SHARP);
            let sign = find(url, start, end, |unit| unit == AT);
            let signed = sign < end;
            let host = if signed { sign.saturating_add(1) } else { start };
            let host_end = name_end(url, host, end);
            let word = find(url, start, sign, |unit| unit == COLON);
            match part {
                Part::Host | Part::Scheme | Part::Query => Ok(Span { from: host, to: host_end }),
                Part::User if signed => Ok(Span { from: start, to: word }),
                Part::Password if signed && word < sign => Ok(Span { from: word.saturating_add(1), to: sign }),
                Part::Port if host_end < end && unit_at(url, host_end) == Some(COLON) => Ok(Span { from: host_end.saturating_add(1), to: end }),
                Part::User | Part::Password | Part::Port => Err(Refusal::Absent),
            }
        }
    }
}

/// 旗 `flags` の UrlApplyScheme が `url` に付けるもの。
///
/// # 契約
/// - 後: スキームがあって URL_APPLY_FORCEAPPLY が無ければ付けない。ファイルの推測、名前の推測、既定 (旗が 0 でも) の順に、頼まれた初めのもの @test(sake win::shlwapi::url::tests::the_url_rules_match_the_windows_grid) @kani(url_applied_flags)
///
/// 篩型で絞らない: 旗はどの値でも (ビットを見るだけ)
#[must_use]
pub fn applied(url: &[u16], flags: u32) -> Applied {
    let scheme = scheme_end(url);
    if scheme.is_some() && flags & FORCE == 0 {
        return Applied::Kept;
    }
    if flags & GUESS_FILE != 0 {
        let whole = scheme.is_some_and(|end| end == 4 && starts_with(url, "file")) && unit_at(url, 5).is_some_and(is_slash) && unit_at(url, 6).is_some_and(is_slash);
        let skip = if whole { 7 } else { 0 };
        if is_file(url, skip) {
            return Applied::File { skip };
        }
    }
    if flags & GUESS_SCHEME != 0 {
        for (word, scheme) in [("ftp", "ftp://"), ("www", "http://"), ("home", "http://"), ("mosaic", "http://")] {
            if url.len() > word.len() && starts_with(url, word) {
                return Applied::Prefixed { scheme, skip: 0 };
            }
        }
    }
    if flags & DEFAULT != 0 || flags == 0 {
        let skip = if unit_at(url, 0) == Some(SLASH) && unit_at(url, 1) == Some(SLASH) { 2 } else { 0 };
        return Applied::Prefixed { scheme: "http://", skip };
    }
    Applied::Kept
}

/// `at` の位置からの列が、ドライブのパスか UNC の名前か。
///
/// # 契約
/// - 後: ドライブの文字と `:`、または `\\` (次が `?` なら除く) なら真 @kani(url_drives) @test(sake win::shlwapi::url::tests::the_rules_match_the_windows_characters)
///
/// 篩型で絞らない: 位置はどの値でも (列の外なら偽)
#[must_use]
pub fn is_file(url: &[u16], at: usize) -> bool {
    let second = unit_at(url, at.saturating_add(1));
    if second == Some(COLON) {
        return is_drive(url, at);
    }
    unit_at(url, at) == Some(BACK) && second == Some(BACK) && unit_at(url, at.saturating_add(2)) != Some(QUESTION)
}

/// ファイルの名前 `path` の、印 (`#` から後ろ) の初めの位置 (無ければ長さ)。
///
/// # 契約
/// - 後: 前に `?` がある初めの `#` か、すぐ前が `.htm`・`.html`・`.hta`・`.xml`・`.doc` の `#` の、早い方の位置 @kani(url_fragments) @test(sake win::shlwapi::url::tests::the_rules_match_the_windows_characters)
///
/// 篩型で絞らない: 列はどの長さでも (読むだけ)
#[must_use]
pub fn fragment(path: &[u16]) -> usize {
    let len = path.len();
    let asked = find(path, 0, len, |unit| unit == QUESTION);
    let first = find(path, 0, len, |unit| unit == SHARP);
    if asked < first {
        return first;
    }
    let mut at = first;
    while at < len {
        let named = |word: &str| at.checked_sub(word.len()).and_then(|from| path.get(from..at)).is_some_and(|tail| starts_with(tail, word));
        if [".htm", ".html", ".hta", ".xml", ".doc"].into_iter().any(named) {
            return at;
        }
        at = find(path, at.saturating_add(1), len, |unit| unit == SHARP);
    }
    len
}

/// 列 `path` の終わりが、区切りの後の `.` か `..` か。
///
/// # 契約
/// - 後: `/.`・`/..` (`\` でも) で終われば真 @kani(url_fragments)
///
/// 篩型で絞らない: 列はどの長さでも (読むだけ)
#[must_use]
pub fn ends_with_dots(path: &[u16]) -> bool {
    let back = |by: usize| path.len().checked_sub(by).and_then(|at| unit_at(path, at));
    let before = if back(2) == Some(DOT) { back(3) } else { back(2) };
    back(1) == Some(DOT) && before.is_some_and(is_slash)
}

/// ファイルの名前 `name` の file の URL。
///
/// # 契約
/// - 後: タブと改行と、終わりの空白以下の字を除き、二重の `\\\\` は一つにし、[`without_marked`] の要素を除き、UNC は `file://`、他は `file:///` の後ろに [`spelled`] の字を並べ、`.` で終わるかサーバーだけなら `/` を足し、[`fragment`] から後ろはそのまま @test(sake win::shlwapi::url::tests::the_rules_match_the_windows_characters)
///
/// 篩型で絞らない: 列はどの長さでも (写すだけ)
#[must_use]
pub fn file_url(name: &[u16]) -> Vec<u16> {
    let mut path: Vec<u16> = name.iter().copied().filter(|&unit| spelled(unit) != Spelled::Dropped).collect();
    while path.last().is_some_and(|&unit| unit <= 0x20) {
        path.pop();
    }
    let unc = unit_at(&path, 0) == Some(BACK) && unit_at(&path, 1) == Some(BACK);
    let doubled = unc && unit_at(&path, 2).is_some_and(is_slash) && unit_at(&path, 3).is_some_and(is_slash);
    let rest = path.get(if doubled { 4 } else if unc { 2 } else { 0 }..).absent_default(Absent::PastEnd);
    let served = unc && !is_drive(rest, 0);
    let (place, mark) = rest.split_at_checked(fragment(rest)).absent(Absent::PastEnd, (rest, &[]));
    let mut url: Vec<u16> = if served { "file://" } else { "file:///" }.encode_utf16().collect();
    let kept = without_marked(place);
    for &unit in &kept {
        match spelled(unit) {
            Spelled::Dropped => {}
            Spelled::Plain(unit) => url.push(unit),
            Spelled::Percent(byte) => url.extend(percent(byte)),
        }
    }
    let alone = served && find(&kept, 0, kept.len(), is_slash) == kept.len();
    if alone || ends_with_dots(place) {
        url.push(SLASH);
    }
    url.extend_from_slice(mark);
    url
}

/// ファイルの名前 `place` から、U+0008 と `|` で始まる要素を、区切りの一つと共に除いたもの。
///
/// # 契約
/// - 後: 区切りは `/` と `\`。残る要素の間の区切りはそのまま @test(sake win::shlwapi::url::tests::the_rules_match_the_windows_characters)
///
/// 篩型で絞らない: 列はどの長さでも (写すだけ)
fn without_marked(place: &[u16]) -> Vec<u16> {
    let mut kept = Vec::with_capacity(place.len());
    let mut start = 0;
    while start < place.len() {
        let end = find(place, start, place.len(), is_slash);
        let next = end.saturating_add(1);
        let part = place.get(start..next.min(place.len())).absent_default(Absent::PastEnd);
        if !part.starts_with(&MARKED) {
            kept.extend_from_slice(part);
        } else if start > 0 && end == place.len() {
            // 終わりの要素を除くときは、前の区切りも除く。
            kept.pop();
        }
        start = next;
    }
    kept
}

/// `%` と、`byte` の大文字の 16 進二桁。
///
/// # 契約
/// - 後: 三つの単位 @kani(url_units)
///
/// 篩型で絞らない: バイトはどの値でも (桁に分けるだけ)
#[must_use]
pub fn percent(byte: u8) -> [u16; 3] {
    [u16::from(b'%'), hex(byte >> 4), hex(byte & 15)]
}

/// 桁 `digit` (15 以下) の大文字の 16 進。
///
/// # 契約
/// - 後: `0` から `9` か `A` から `F` @kani(url_units)
///
/// 篩型で絞らない: 桁は呼び手が 4 ビットに切る (足し算は 8 ビットで回るだけ)
fn hex(digit: u8) -> u16 {
    u16::from(if digit < 10 { b'0'.wrapping_add(digit) } else { b'A'.wrapping_add(digit).wrapping_sub(10) })
}

/// 部分 `which` の列。`keep` は URL_PARTFLAG_KEEPSCHEME。
///
/// # 契約
/// - 拒む: 宛先の無い URL は `Fail`、宛先に無い部分は `Absent`
/// - 後: [`part`] の範囲の列。スキームは小文字。file の宛先と、スキームと問い合わせの前には何も置かない @test(sake win::shlwapi::url::tests::the_url_rules_match_the_windows_grid)
///
/// 篩型で絞らない: 列はどの長さでも (写すだけ)
pub fn part_text(url: &[u16], which: Part, keep: bool) -> Result<Vec<u16>, Refusal> {
    let span = part(url, which)?;
    let text = span.of(url);
    let scheme = scheme_end(url).and_then(|end| url.get(..end)).absent_default(Absent::NotFound);
    let lower = |units: &[u16]| -> Vec<u16> { units.iter().map(|&unit| match u8::try_from(unit) { Ok(byte) => u16::from(byte.to_ascii_lowercase()), Err(TryFromIntError { .. }) => unit }).collect() };
    Ok(match which {
        Part::Scheme => lower(text),
        Part::Query => text.to_vec(),
        Part::Host | Part::User | Part::Password | Part::Port => {
            if !keep || kind_of(scheme) == Kind::File {
                text.to_vec()
            } else {
                let mut kept = lower(scheme);
                kept.push(u16::from(b':'));
                kept.extend_from_slice(text);
                kept
            }
        }
    })
}

/// 旗 `flags` の UrlApplyScheme の列。
///
/// # 契約
/// - 拒む: 付けないなら `None` (S_FALSE)
/// - 後: [`applied`] の列 @test(sake win::shlwapi::url::tests::the_url_rules_match_the_windows_grid) @test(sake win::shlwapi::url::tests::the_rules_match_the_windows_characters)
///
/// 篩型で絞らない: 列はどの長さでも (写すだけ)
#[must_use]
pub fn applied_text(url: &[u16], flags: u32) -> Option<Vec<u16>> {
    match applied(url, flags) {
        Applied::Kept => None,
        Applied::File { skip } => Some(file_url(url.get(skip..).absent_default(Absent::PastEnd))),
        Applied::Prefixed { scheme, skip } => {
            let mut text: Vec<u16> = scheme.encode_utf16().collect();
            text.extend_from_slice(url.get(skip..).absent_default(Absent::PastEnd));
            Some(text)
        }
    }
}

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;
