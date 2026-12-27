//! パスについて答えるだけの規則。

use super::*;

/// PathIsRoot。
///
/// # 契約
/// - 後: [`root_only`]。A は `\\?` で始まれば偽 @test(sake::guests pathgridw::the_default_host_matches_windows) @test(sake::guests pathgrid::the_default_host_matches_windows) @kani(path_is_root_never_panics)
#[must_use]
pub fn is_root(form: Form, s: &[u16]) -> bool {
    !(matches!(form, Form::Ansi(_)) && question(s)) && root_only(form, s)
}

/// PathIsRelative。
///
/// # 契約
/// - 後: 空なら真。`\` か `X:` (X は ASCII の英字) で始まれば偽、他は真 @test(sake::guests pathgridw::the_default_host_matches_windows) @test(sake::guests pathgrid::the_default_host_matches_windows) @kani(path_is_relative_never_panics)
#[must_use]
pub fn is_relative(s: &[u16]) -> bool {
    !(at(s, 0) == BACKSLASH || drive_at(s, 0))
}

/// PathIsUNC。
///
/// # 契約
/// - 後: `\\` で始まり、3 単位目が `?` でない (W は `\\?\UNC\` も) なら真 @test(sake::guests pathgridw::the_default_host_matches_windows) @test(sake::guests pathgrid::the_default_host_matches_windows) @kani(path_is_unc_never_panics)
#[must_use]
pub fn is_unc(form: Form, s: &[u16]) -> bool {
    plain_unc(s) || prefixed_unc(form, s)
}

/// PathGetDriveNumber: `X:` の X の番号 (A=0)、無ければ -1。W は `\\?\` を飛ばす。
///
/// # 契約
/// - 後: (W は `\\?\` の後ろの) 先頭が ASCII の英字と `:` なら 0 から 25、他は -1 @test(sake::guests pathgridw::the_default_host_matches_windows) @test(sake::guests pathgrid::the_default_host_matches_windows) @kani(path_get_drive_number_never_panics)
#[must_use]
pub fn drive_number(form: Form, s: &[u16]) -> i32 {
    let start = if form.prefixes() && starts(s, b"\\\\?\\", false) { 4 } else { 0 };
    if !drive_at(s, start) {
        return -1;
    }
    let letter = at(s, start) | 0x20;
    i32::from(letter.saturating_sub(0x61))
}

/// PathIsFileSpec。
///
/// # 契約
/// - 後: 字の頭に `\` も `:` も無ければ真 @test(sake::guests pathgridw::the_default_host_matches_windows) @test(sake::guests pathgrid::the_default_host_matches_windows) @kani(path_is_file_spec_never_panics)
#[must_use]
pub fn is_file_spec(form: Form, s: &[u16]) -> bool {
    find_head(form.walk(), s, 0, BACKSLASH).is_none() && find_head(form.walk(), s, 0, COLON).is_none()
}

/// PathIsUNCServer: `\\server` (後ろに `\` が無い)。
///
/// # 契約
/// - 後: `\\` で始まり 3 単位目が `?` でなく (`\\?` は偽、guest/pathgrid.h の `\\?`) 3 単位目から、または W の `\\?\UNC\` の後ろに `\` が無ければ真 @test(sake::guests pathgridw::the_default_host_matches_windows) @test(sake::guests pathgrid::the_default_host_matches_windows) @kani(path_is_unc_server_never_panics)
#[must_use]
pub fn is_unc_server(form: Form, s: &[u16]) -> bool {
    let start = if prefixed_unc(form, s) {
        8
    } else if plain_unc(s) {
        2
    } else {
        return false;
    };
    find_head(form.walk(), s, start, BACKSLASH).is_none()
}

/// PathIsUNCServerShare: `\\server\share` (後ろに `\` がちょうど一つ)。
///
/// # 契約
/// - 後: `\\` (W は `\\?\UNC\`) の後ろに `\` がちょうど一つなら真。`\\?` の他の形は偽 @test(sake::guests pathgridw::the_default_host_matches_windows) @test(sake::guests pathgrid::the_default_host_matches_windows) @kani(path_is_unc_server_share_never_panics)
#[must_use]
pub fn is_unc_server_share(form: Form, s: &[u16]) -> bool {
    let start = if prefixed_unc(form, s) {
        8
    } else if plain_unc(s) {
        2
    } else {
        return false;
    };
    heads_of(form.walk(), s, start, s.len(), BACKSLASH).1 == 1
}
