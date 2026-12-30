//! パスの中の場所を求める規則。

use super::*;

/// PathFindFileName: ファイルの名前の初めの位置。
///
/// # 契約
/// - 後: 区切り (`\`・`/`、と区切りで分けた部分に一つだけある `:`) のうち、次の字が区切りでも終わりでもない最後のものの次の
///   位置。無ければ 0 @test(sake::guests pathgridw::the_default_host_matches_windows) @test(sake::guests pathgrid::the_default_host_matches_windows) @kani(path_find_file_name_never_panics)
#[must_use]
pub fn find_file_name(form: Form, s: &[u16]) -> usize {
    // 一度の歩きで決める: `:` が切るかは、その部分が終わる (区切りか文字列の終わり) までに `:` が一つだけかで分かる。部分の
    // `:` の切れ目はその部分を閉じる区切りより前なので、部分の終わりで先に `:` の切れ目を、次に区切りの切れ目を当てる。
    let mut last = 0usize;
    let mut colons = 0usize;
    let mut colon_cut = None;
    let mut i = 0usize;
    while i < s.len() {
        let unit = at(s, i);
        let following = step(form.walk(), s, i);
        let next = at(s, following);
        let opens = next != NUL && !separator(next);
        if separator(unit) {
            if colons == 1
                && let Some(cut) = colon_cut
            {
                last = cut;
            }
            colons = 0;
            colon_cut = None;
            if opens {
                last = following;
            }
        } else if unit == COLON {
            colons = colons.saturating_add(1);
            colon_cut = if opens { Some(following) } else { None };
        }
        i = following;
    }
    if colons == 1
        && let Some(cut) = colon_cut
    {
        last = cut;
    }
    last
}

/// PathFindExtension: 拡張子の `.` の位置 (無ければ終わり)。
///
/// # 契約
/// - 後: 最後の `\` か空白より後ろの最後の `.` の位置、無ければ文字列の長さ @test(sake::guests pathgridw::the_default_host_matches_windows) @test(sake::guests pathgrid::the_default_host_matches_windows) @kani(path_find_extension_never_panics)
#[must_use]
pub fn find_extension(form: Form, s: &[u16]) -> usize {
    let mut dot = None;
    let mut i = 0usize;
    while i < s.len() {
        match at(s, i) {
            BACKSLASH | SPACE => dot = None,
            DOT => dot = Some(i),
            _ => {}
        }
        i = step(form.walk(), s, i);
    }
    dot.absent(Absent::NotFound, s.len())
}

/// 最後の字の頭 (空なら 0)。
///
/// # 契約
/// - 後: 字の頭の最後、空なら 0 @kani(path_remove_backslash_never_panics)
pub(super) fn last_head(form: Form, s: &[u16]) -> usize {
    head_before(form.walk(), s, s.len()).absent(Absent::Empty, 0)
}

/// PathSkipRoot: 根の後ろの位置 (無ければ `None`)。
///
/// # 契約
/// - 拒む: 根が無い、`\` の続かない `X:`、A の `\\?` は `None`
/// - 後: `X:` に `\` が続かなければ `None`、A の `\\?` は `None`、他は [`after_root`] @test(sake::guests pathgridw::the_default_host_matches_windows) @test(sake::guests pathgrid::the_default_host_matches_windows) @kani(path_skip_root_never_panics)
#[must_use]
pub fn skip_root(form: Form, s: &[u16]) -> Option<usize> {
    if (root_drive_at(form, s) && at(s, 2) != BACKSLASH) || (matches!(form, Form::Ansi(_)) && question(s)) {
        return None;
    }
    after_root(form, s)
}

/// PathFindNextComponent: 初めの `\` (続けば二つ目) の後ろ。`\` が無ければ終わり、空なら `None`。
///
/// # 契約
/// - 拒む: 空なら `None`
/// - 後: 空なら `None`。初めの字の頭の `\` の次 (それも `\` ならその次)、無ければ文字列の長さ @test(sake::guests pathgridw::the_default_host_matches_windows) @test(sake::guests pathgrid::the_default_host_matches_windows) @kani(path_find_next_component_never_panics)
#[must_use]
pub fn find_next_component(form: Form, s: &[u16]) -> Option<usize> {
    if s.is_empty() {
        return None;
    }
    let Some(slash) = find_head(form.walk(), s, 0, BACKSLASH) else { return Some(s.len()) };
    let after = slash.saturating_add(1);
    Some(if at(s, after) == BACKSLASH { after.saturating_add(1) } else { after })
}

/// PathGetArgs: 引数の初めの位置 (無ければ終わり)。
///
/// # 契約
/// - 後: `"` の外の初めの空白の後ろの空白を全て越えた位置、無ければ文字列の長さ @test(sake::guests pathgridw::the_default_host_matches_windows) @test(sake::guests pathgrid::the_default_host_matches_windows) @kani(path_get_args_never_panics)
#[must_use]
pub fn get_args(form: Form, s: &[u16]) -> usize {
    let Some(space) = first_bare_space(form, s) else { return s.len() };
    space.saturating_add(spaces_from(s, space))
}

/// `"` の外の初めの空白の位置 (無ければ `None`)。
///
/// # 契約
/// - 拒む: `"` の外に空白が無ければ `None`
/// - 後: 字の頭を歩き、`"` で内と外を替え、外の初めの空白の位置 @test(sake-shlwapi-core::path::calls tests::the_rules_match_the_windows_grids) @kani(path_get_args_never_panics)
pub(super) fn first_bare_space(form: Form, s: &[u16]) -> Option<usize> {
    let mut quoted = false;
    let mut i = 0usize;
    while i < s.len() {
        match at(s, i) {
            SPACE if !quoted => return Some(i),
            QUOTE => quoted = !quoted,
            _ => {}
        }
        i = step(form.walk(), s, i);
    }
    None
}
