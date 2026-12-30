//! URL の部分の場所を求める。

use super::*;

/// 宛先の、名前の後ろの番号の前の `:` の位置 (無ければ `to`)。`[` で始まる名前は、`]` の前の `:` を名前に含む。
///
/// # 契約
/// - 後: `from` 以上 `to` 以下の位置 @kani(url_part_spans)
pub(super) fn name_end(url: &[u16], from: usize, to: usize) -> usize {
    let closed = if unit_at(url, from) == Some(b'['.into()) { find(url, from, to, |unit| unit == b']'.into()) } else { to };
    find(url, if closed == to { from } else { closed }, to, |unit| unit == COLON)
}

/// URL `url` の部分 `part` の範囲。
///
/// # 契約
/// - 拒む: 宛先の無い URL の宛先の部分は `Fail`、宛先に無い名前・合言葉・番号は `Absent`
/// - 後: 列の中の範囲。SCHEME と QUERY は無ければ空。QUERY は初めの `?` の後ろで、初めの `#` がその後ろにあればその前まで。スキームのすぐ後が `#` なら (file の他は) 空 @test(sake-shlwapi-core::url::calls tests::the_url_rules_match_the_windows_grid)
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
/// - 後: 列の中の範囲で、file の他の宛先の部分は区切りを含まない @kani(url_part_spans) @test(sake-shlwapi-core::url::calls tests::the_url_rules_match_the_windows_grid)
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
/// - 後: スキームがあって URL_APPLY_FORCEAPPLY が無ければ付けない。ファイルの推測、名前の推測、既定 (旗が 0 でも) の順に、頼まれた初めのもの @test(sake-shlwapi-core::url::calls tests::the_url_rules_match_the_windows_grid) @kani(url_applied_flags)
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
/// - 後: ドライブの文字と `:`、または `\\` (次が `?` なら除く) なら真 @kani(url_drives) @test(sake-shlwapi-core::url::calls tests::the_rules_match_the_windows_characters)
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
/// - 後: 前に `?` がある初めの `#` か、すぐ前が `.htm`・`.html`・`.hta`・`.xml`・`.doc` の `#` の、早い方の位置 @kani(url_fragments) @test(sake-shlwapi-core::url::calls tests::the_rules_match_the_windows_characters)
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
#[must_use]
pub fn ends_with_dots(path: &[u16]) -> bool {
    let back = |by: usize| path.len().checked_sub(by).and_then(|at| unit_at(path, at));
    let before = if back(2) == Some(DOT) { back(3) } else { back(2) };
    back(1) == Some(DOT) && before.is_some_and(is_slash)
}
