//! 根と接頭辞の形 (ドライブ、UNC、W の `\\?\` の接頭辞) の規則。どれも guest/pathgrid.h の格子から決めた。

use super::{BACKSLASH, COLON, Form, NUL, QUESTION, at, find_head};

/// ASCII の英字か (ドライブの文字。é や全角の英字は入らない、guest/pathgrid.h の手で選んだ文字列)。
///
/// # 契約
/// - 後: A-Z か a-z なら真 @kani(path_skip_root_never_panics)
///
/// 篩型で絞らない: 単位はどの値でも (比べるだけ)
#[flux_rs::spec(fn(u16) -> bool)]
pub(super) const fn alpha(unit: u16) -> bool {
    matches!(unit, 0x41..=0x5A | 0x61..=0x7A)
}

/// 位置 `i` から `X:` (X は ASCII の英字) か。
///
/// # 契約
/// - 後: `i` の単位が英字で次が `:` なら真 @kani(path_get_drive_number_never_panics)
///
/// 篩型で絞らない: 位置はどの値でも (外は 0)
#[flux_rs::spec(fn(&[u16], usize) -> bool)]
pub(super) fn drive_at(s: &[u16], i: usize) -> bool {
    alpha(at(s, i)) && at(s, i.saturating_add(1)) == COLON
}

/// 文字列 `s` が ASCII の `prefix` で始まるか (`fold` なら英字の大小を区別しない)。
///
/// # 契約
/// - 後: 先頭の `prefix` の長さの単位が `prefix` と等しい (`fold` なら ASCII の大文字を小文字にして) @kani(path_skip_root_never_panics)
///
/// 篩型で絞らない: 文字列はどの長さでも (比べるだけ)
#[flux_rs::spec(fn(&[u16], &[u8], bool) -> bool)]
pub(super) fn starts(s: &[u16], prefix: &[u8], fold: bool) -> bool {
    let low = |unit: u16| if fold && matches!(unit, 0x41..=0x5A) { unit.saturating_add(0x20) } else { unit };
    // 短い文字列は字を比べる前に外れる (足りない所は終わりの 0 で、接頭辞に 0 は無い)。
    s.len() >= prefix.len() && prefix.iter().enumerate().all(|(i, &byte)| low(at(s, i)) == low(u16::from(byte)) && at(s, i) != NUL)
}

/// `\\?\UNC\` で始まる (W だけが扱う)。
///
/// # 契約
/// - 後: W で、大小を区別せずに `\\?\UNC\` で始まれば真 @test(sake::guests pathgridw::the_default_host_matches_windows)
///
/// 篩型で絞らない: 文字列はどの長さでも (比べるだけ)
#[flux_rs::spec(fn(Form, &[u16]) -> bool)]
pub(super) fn prefixed_unc(form: Form, s: &[u16]) -> bool {
    form.prefixes() && starts(s, b"\\\\?\\unc\\", true)
}

/// `\\?\X:` で始まる (W だけが扱う)。
///
/// # 契約
/// - 後: W で、`\\?\` に続いて英字と `:` なら真 @test(sake::guests pathgridw::the_default_host_matches_windows)
///
/// 篩型で絞らない: 文字列はどの長さでも (比べるだけ)
#[flux_rs::spec(fn(Form, &[u16]) -> bool)]
pub(super) fn prefixed_disk(form: Form, s: &[u16]) -> bool {
    form.prefixes() && starts(s, b"\\\\?\\", false) && drive_at(s, 4)
}

/// 根のドライブの文字か: ASCII の英字、W ではさらに U+00C0 から U+00FF の × (U+00D7) と ÷ (U+00F7) の他
/// (guest/pathgrid.h の DRIVE_UNITS: À ß é ÿ は根、ª µ º × ÷ Ā ı ſ α А Ⅰ K Ⓐ ア 一 Ａ ａ は根でない)。PathIsRelative と
/// PathGetDriveNumber は W でも ASCII の英字だけ ([`drive_at`])。
///
/// # 契約
/// - 後: 先頭が根のドライブの文字で次が `:` なら真 @test(sake::guests pathgridw::the_default_host_matches_windows) @kani(path_skip_root_never_panics)
///
/// 篩型で絞らない: 文字列はどの長さでも (比べるだけ)
#[flux_rs::spec(fn(Form, &[u16]) -> bool)]
pub(super) fn root_drive_at(form: Form, s: &[u16]) -> bool {
    let unit = at(s, 0);
    let letter = alpha(unit) || (form.prefixes() && matches!(unit, 0xC0..=0xFF) && unit != 0xD7 && unit != 0xF7);
    letter && at(s, 1) == COLON
}

/// `\\?\Volume{GUID}` の `}` の次の位置。
pub(super) const VOLUME_END: usize = 48;

/// `\\?\Volume{GUID}` で始まる (W だけが扱う)。名前 (ASCII の大小は区別しない) と GUID の
/// 16 進の字の大小はどの組でもよい (guest/pathgrid.h の VOLUMES。字の数か区切りが違う、`g` を含む GUID、名前に ASCII でない
/// 字がある `\\?\VO<U+30BD>UME{..}` は根でない)。
///
/// # 契約
/// - 後: W で、`\\?\` に大小を区別しない `Volume`、`{`、8-4-4-4-12 の 16 進と `-`、`}` が続けば真 @test(sake::guests pathgridw::the_default_host_matches_windows) @kani(path_skip_root_never_panics)
///
/// 篩型で絞らない: 文字列はどの長さでも (比べるだけ)
#[flux_rs::spec(fn(Form, &[u16]) -> bool)]
pub(super) fn prefixed_volume(form: Form, s: &[u16]) -> bool {
    if !(form.prefixes() && starts(s, b"\\\\?\\volume{", true)) {
        return false;
    }
    let mut place = 11usize;
    while place < VOLUME_END.saturating_sub(1) {
        let unit = at(s, place);
        let fits = match place {
            19 | 24 | 29 | 34 => unit == 0x2D,
            _ => matches!(unit, 0x30..=0x39 | 0x41..=0x46 | 0x61..=0x66),
        };
        if !fits {
            return false;
        }
        place = place.saturating_add(1);
    }
    at(s, VOLUME_END.saturating_sub(1)) == 0x7D
}

/// `\\?` で始まる。
///
/// # 契約
/// - 後: 先頭の 3 単位が `\\?` なら真 @kani(path_skip_root_never_panics)
///
/// 篩型で絞らない: 文字列はどの長さでも (比べるだけ)
#[flux_rs::spec(fn(&[u16]) -> bool)]
pub(super) fn question(s: &[u16]) -> bool {
    at(s, 0) == BACKSLASH && at(s, 1) == BACKSLASH && at(s, 2) == QUESTION
}

/// `\\` で始まり、3 単位目が `?` でない (UNC の名前)。
///
/// # 契約
/// - 後: `\\` で始まり `\\?` でなければ真 @kani(path_is_unc_never_panics)
///
/// 篩型で絞らない: 文字列はどの長さでも (比べるだけ)
#[flux_rs::spec(fn(&[u16]) -> bool)]
pub(super) fn plain_unc(s: &[u16]) -> bool {
    at(s, 0) == BACKSLASH && at(s, 1) == BACKSLASH && at(s, 2) != QUESTION
}

/// 位置 `i` 以後の字の頭の次の `\` の後ろへ (無ければ終わり。932 の 2 バイトの字の 2 バイト目の 0x5C は区切りでない、
/// guest/pathgrid.ja-golden の `\\L\`)。
///
/// # 契約
/// - 後: `i` 以後の初めの字の頭の `\` の次の位置と真、無ければ文字列の長さと偽 @test(sake win::shlwapi::path::rules::tests::the_rules_match_the_windows_grids) @kani(path_skip_root_never_panics)
///
/// 篩型で絞らない: 位置はどの値でも (終わりで止まる)
#[flux_rs::spec(fn(Form, &[u16], usize) -> (bool, usize))]
pub(super) fn next_segment(form: Form, s: &[u16], i: usize) -> (bool, usize) {
    match find_head(form.walk(), s, i, BACKSLASH) {
        Some(place) => (true, place.saturating_add(1)),
        None => (false, s.len()),
    }
}

/// 根の終わりの印 (根の最後の単位の位置)。根が無ければ `None`。
///
/// # 契約
/// - 拒む: 根の形で始まらなければ `None`
/// - 後: `\\?\UNC\` は 7、`\\?\X:` は `\` が続けば 6 で他は 5、`\\` は 1、`\` は 0、`X:` は `\` が続けば 2 で他は 1 @test(sake::guests pathgridw::the_default_host_matches_windows)
///
/// 篩型で絞らない: 文字列はどの長さでも (比べるだけ)
#[flux_rs::spec(fn(Form, &[u16]) -> Option<usize>)]
pub(super) fn root_mark(form: Form, s: &[u16]) -> Option<usize> {
    if prefixed_unc(form, s) {
        return Some(7);
    }
    if prefixed_disk(form, s) {
        return Some(if at(s, 6) == BACKSLASH { 6 } else { 5 });
    }
    if prefixed_volume(form, s) {
        return Some(if at(s, VOLUME_END) == BACKSLASH { VOLUME_END } else { VOLUME_END.saturating_sub(1) });
    }
    if at(s, 0) == BACKSLASH {
        return Some(usize::from(at(s, 1) == BACKSLASH));
    }
    if root_drive_at(form, s) {
        return Some(if at(s, 2) == BACKSLASH { 2 } else { 1 });
    }
    None
}

/// 根だけの文字列か (PathIsRoot の W の規則)。
///
/// # 契約
/// - 後: `\`・`X:\`・`\\server`・`\\server\share` (と W の `\\?\X:\`・`\\?\UNC\server\share`) なら真 @test(sake::guests pathgridw::the_default_host_matches_windows)
///
/// 篩型で絞らない: 文字列はどの長さでも (比べるだけ)
#[flux_rs::spec(fn(Form, &[u16]) -> bool)]
pub(super) fn root_only(form: Form, s: &[u16]) -> bool {
    let Some(mark) = root_mark(form, s) else { return false };
    if prefixed_unc(form, s) || plain_unc(s) {
        let next = mark.saturating_add(1);
        if next >= s.len() {
            return true;
        }
        let (found, after) = next_segment(form, s, next);
        if after >= s.len() {
            return !found;
        }
        let (more, end) = next_segment(form, s, after);
        return !more && end >= s.len();
    }
    at(s, mark) == BACKSLASH && mark.saturating_add(1) >= s.len()
}

/// 根の後ろの位置 (PathCchSkipRoot の規則)。根が無いか、扱わない `\\?` の形なら `None`。
///
/// # 契約
/// - 拒む: 空、根が無い、A の扱わない `\\?` の形は `None`
/// - 後: 根の印の次の位置。UNC はサーバーと (空でなければ) 共有の名前の後ろ @test(sake::guests pathgridw::the_default_host_matches_windows)
///
/// 篩型で絞らない: 文字列はどの長さでも (比べるだけ)
#[flux_rs::spec(fn(Form, &[u16]) -> Option<usize>)]
pub(super) fn after_root(form: Form, s: &[u16]) -> Option<usize> {
    if s.is_empty() || (question(s) && !prefixed_unc(form, s) && !prefixed_disk(form, s) && !prefixed_volume(form, s)) {
        return None;
    }
    let mut end = root_mark(form, s)?.saturating_add(1);
    if prefixed_unc(form, s) {
        end = next_segment(form, s, end).1;
        end = next_segment(form, s, end).1;
    } else if plain_unc(s) {
        end = next_segment(form, s, end).1;
        if at(s, end) != BACKSLASH {
            end = next_segment(form, s, end).1;
        }
    }
    Some(end)
}
