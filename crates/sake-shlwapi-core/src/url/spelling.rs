//! URL を組み立てる: ファイルの URL、百分率の綴り、部分や整えた結果の列。

use super::*;

/// ファイルの名前 `name` の file の URL。
///
/// # 契約
/// - 後: タブと改行と、終わりの空白以下の字を除き、二重の `\\\\` は一つにし、[`without_marked`] の要素を除き、UNC は `file://`、他は `file:///` の後ろに [`spelled`] の字を並べ、`.` で終わるかサーバーだけなら `/` を足し、[`fragment`] から後ろはそのまま @test(sake-shlwapi-core::url::calls tests::the_rules_match_the_windows_characters)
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
/// - 後: 区切りは `/` と `\`。残る要素の間の区切りはそのまま @test(sake-shlwapi-core::url::calls tests::the_rules_match_the_windows_characters)
pub(super) fn without_marked(place: &[u16]) -> Vec<u16> {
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
#[must_use]
pub fn percent(byte: u8) -> [u16; 3] {
    [u16::from(b'%'), hex(byte >> 4), hex(byte & 15)]
}

/// 桁 `digit` (15 以下) の大文字の 16 進。
///
/// # 契約
/// - 後: `0` から `9` か `A` から `F` @kani(url_units)
pub(super) fn hex(digit: u8) -> u16 {
    u16::from(if digit < 10 { b'0'.wrapping_add(digit) } else { b'A'.wrapping_add(digit).wrapping_sub(10) })
}

/// 部分 `which` の列。`keep` は URL_PARTFLAG_KEEPSCHEME。
///
/// # 契約
/// - 拒む: 宛先の無い URL は `Fail`、宛先に無い部分は `Absent`
/// - 後: [`part`] の範囲の列。スキームは小文字。file の宛先と、スキームと問い合わせの前には何も置かない @test(sake-shlwapi-core::url::calls tests::the_url_rules_match_the_windows_grid)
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
/// - 後: [`applied`] の列 @test(sake-shlwapi-core::url::calls tests::the_url_rules_match_the_windows_grid) @test(sake-shlwapi-core::url::calls tests::the_rules_match_the_windows_characters)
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
