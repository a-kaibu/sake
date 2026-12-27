//! バッファの中のパスを書き換える規則。

use super::*;

/// PathRemoveFileSpec: 最後の部分を消す。消せば真。
///
/// # 契約
/// - 後: 空なら偽で変えない。根 (W は `\\?\X:` も) の後ろの最後の `\` で切る (前の字も `\` ならそれも 0、それが UNC の根の
///   最後の `\` なら次の単位も 0)。`\` が無ければ根の後ろを 0 にし、根だけなら偽 @test(sake::guests pathgridw::the_default_host_matches_windows) @test(sake::guests pathgrid::the_default_host_matches_windows) @kani(path_remove_file_spec_never_panics)
#[flux_rs::spec(fn(Form, &[u16], &mut Buffer) -> bool)]
#[must_use]
pub fn remove_file_spec(form: Form, s: &[u16], buffer: &mut Buffer) -> bool {
    if s.is_empty() {
        return false;
    }
    let root = file_spec_root(form, s);
    let (last, _) = heads_of(form.walk(), s, root, s.len(), BACKSLASH);
    if let Some(slash) = last
        && slash != root
    {
        buffer.set(slash, NUL);
        if let Some(before) = head_before(form.walk(), s, slash)
            && at(s, before) == BACKSLASH
        {
            buffer.set(before, NUL);
        }
        if after_root(form, s).is_some_and(|end| end == slash.saturating_add(1)) && slash.saturating_add(1) < s.len() {
            buffer.set(slash.saturating_add(1), NUL);
        }
        return true;
    }
    if root >= s.len() {
        return false;
    }
    buffer.set(root, NUL);
    true
}

/// PathRemoveFileSpec が `\` を探し始める位置 (根の後ろ)。
///
/// # 契約
/// - 後: W の `\\?\X:` は 6 (`\` が続けば 7)、`X:` は 2 (`\` が続けば 3)。他は先頭の `\`、`?` が続かなければ二つ目の `\` と
///   `X:` と、空でない部分が続く `\` を越えた位置 @test(sake::guests pathgridw::the_default_host_matches_windows) @test(sake::guests pathgrid::the_default_host_matches_windows)
pub(super) fn file_spec_root(form: Form, s: &[u16]) -> usize {
    let fixed = if prefixed_disk(form, s) {
        Some(6usize)
    } else if prefixed_volume(form, s) {
        Some(VOLUME_END)
    } else if root_drive_at(form, s) {
        Some(2usize)
    } else {
        None
    };
    if let Some(root) = fixed {
        return if at(s, root) == BACKSLASH { root.saturating_add(1) } else { root };
    }
    let mut root = 0usize;
    if at(s, root) == BACKSLASH {
        root = root.saturating_add(1);
    }
    if at(s, root.saturating_add(1)) != QUESTION {
        if at(s, root) == BACKSLASH {
            root = root.saturating_add(1);
        }
        if root > 1 && drive_at(s, root) {
            root = root.saturating_add(2);
        }
        let next = at(s, root.saturating_add(1));
        if at(s, root) == BACKSLASH && next != NUL && next != BACKSLASH {
            root = root.saturating_add(1);
        }
    }
    root
}

/// PathRemoveBackslash: 最後の字が `\` で根だけでなければ 0 にする。最後の字の位置を返す。
///
/// # 契約
/// - 後: 最後の字の頭 (空なら 0) を返し、それが `\` で [`is_root`] が偽なら 0 にする @test(sake::guests pathgridw::the_default_host_matches_windows) @test(sake::guests pathgrid::the_default_host_matches_windows) @kani(path_remove_backslash_never_panics)
#[flux_rs::spec(fn(Form, &[u16], &mut Buffer) -> usize)]
#[must_use]
pub fn remove_backslash(form: Form, s: &[u16], buffer: &mut Buffer) -> usize {
    let last = last_head(form, s);
    if at(s, last) == BACKSLASH && !is_root(form, s) {
        buffer.set(last, NUL);
    }
    last
}

/// PathAddBackslash: 最後の字が `\` でなければ `\` を足す。新しい終わりの位置を返す (長すぎれば `None`)。
///
/// # 契約
/// - 拒む: 長さ + 1 が MAX_PATH 以上なら `None`
/// - 後: 長さ + 1 が MAX_PATH 以上 (259 単位以上、guest/pathgrid.h の `#259`) なら `None` で変えない。空なら 0。最後の字が `\` でなければ終わりに `\` と 0 を書いて
///   長さ + 1、他は長さ @test(sake::guests pathgridw::the_default_host_matches_windows) @test(sake::guests pathgrid::the_default_host_matches_windows) @kani(path_add_backslash_never_panics)
#[flux_rs::spec(fn(Form, &[u16], &mut Buffer) -> Option<usize>)]
#[must_use]
pub fn add_backslash(form: Form, s: &[u16], buffer: &mut Buffer) -> Option<usize> {
    if s.len().saturating_add(1) >= MAX_PATH {
        return None;
    }
    if s.is_empty() || at(s, last_head(form, s)) == BACKSLASH {
        return Some(s.len());
    }
    buffer.put(s.len(), &[BACKSLASH, NUL]);
    Some(s.len().saturating_add(1))
}

/// PathStripPath: ファイルの名前 ([`find_file_name`]) を先頭へ写す。
///
/// # 契約
/// - 後: ファイルの名前が先頭でなければ、名前と終わりの 0 を先頭へ写す (後ろの単位はそのまま) @test(sake::guests pathgridw::the_default_host_matches_windows) @test(sake::guests pathgrid::the_default_host_matches_windows) @kani(path_strip_path_never_panics)
#[flux_rs::spec(fn(Form, &[u16], &mut Buffer))]
pub fn strip_path(form: Form, s: &[u16], buffer: &mut Buffer) {
    let name = find_file_name(form, s);
    if name != 0 {
        let mut moved = s.get(name..).absent_default(Absent::PastEnd).to_vec();
        moved.push(NUL);
        buffer.put(0, &moved);
    }
}

/// PathStripToRoot: 根だけを残す。根があれば真。
///
/// # 契約
/// - 後: 空なら偽で変えない。根が無ければ (A は `\\?` で始まるときも) 先頭を 0 にして偽。他は根の後ろで [`cut_trimmed`] して真 @test(sake::guests pathgridw::the_default_host_matches_windows) @test(sake::guests pathgrid::the_default_host_matches_windows) @kani(path_strip_to_root_never_panics)
#[flux_rs::spec(fn(Form, &[u16], &mut Buffer) -> bool)]
#[must_use]
pub fn strip_to_root(form: Form, s: &[u16], buffer: &mut Buffer) -> bool {
    if s.is_empty() {
        return false;
    }
    let end = if matches!(form, Form::Ansi(_)) && question(s) { None } else { after_root(form, s) };
    let Some(end) = end else {
        buffer.set(0, NUL);
        return false;
    };
    cut_trimmed(form, s, buffer, end);
    true
}

/// PathRemoveExtension: 拡張子の `.` を 0 にする。
///
/// # 契約
/// - 後: [`find_extension`] が終わりでなければ、その位置を 0 にする @test(sake::guests pathgridw::the_default_host_matches_windows) @test(sake::guests pathgrid::the_default_host_matches_windows) @kani(path_remove_extension_never_panics)
#[flux_rs::spec(fn(Form, &[u16], &mut Buffer))]
pub fn remove_extension(form: Form, s: &[u16], buffer: &mut Buffer) {
    let dot = find_extension(form, s);
    if dot < s.len() {
        buffer.set(dot, NUL);
    }
}

/// PathUnquoteSpaces: 両端の `"` を外す。外せば真。
///
/// # 契約
/// - 後: 先頭と最後の単位が `"` (一つの `"` だけでもよい) なら、間を先頭へ写して 0 を書き、元の最後の位置も 0 にして真。他は偽で変えない @test(sake::guests pathgridw::the_default_host_matches_windows) @test(sake::guests pathgrid::the_default_host_matches_windows) @kani(path_unquote_spaces_never_panics)
#[flux_rs::spec(fn(&[u16], &mut Buffer) -> bool)]
#[must_use]
pub fn unquote_spaces(s: &[u16], buffer: &mut Buffer) -> bool {
    let Some(last) = s.len().checked_sub(1) else { return false };
    if at(s, 0) != QUOTE || at(s, last) != QUOTE {
        return false;
    }
    let mut inner = s.get(1..last).absent_default(Absent::PastEnd).to_vec();
    inner.push(NUL);
    buffer.put(0, &inner);
    buffer.set(last, NUL);
    true
}

/// PathRemoveBlanks: 先頭と最後の空白を除く。
///
/// # 契約
/// - 後: 空なら変えない。先頭の空白を飛ばした残りを先頭へ写して 0 を書き、残りの最後の空白の並びの初めも 0 にする @test(sake::guests pathgridw::the_default_host_matches_windows) @test(sake::guests pathgrid::the_default_host_matches_windows) @kani(path_remove_blanks_never_panics)
#[flux_rs::spec(fn(&[u16], &mut Buffer))]
pub fn remove_blanks(s: &[u16], buffer: &mut Buffer) {
    if s.is_empty() {
        return;
    }
    let lead = spaces_from(s, 0);
    let rest = s.get(lead..).absent_default(Absent::PastEnd);
    let mut moved = rest.to_vec();
    moved.push(NUL);
    buffer.put(0, &moved);
    let mut kept = rest.len();
    while let Some(before) = kept.checked_sub(1)
        && at(rest, before) == SPACE
    {
        kept = before;
    }
    buffer.set(kept, NUL);
}

/// PathRemoveArgs: 引数とその前の空白を除く。
///
/// # 契約
/// - 後: `"` の外に空白が無ければ変えない。あれば初めの空白を 0 にし、引数 ([`get_args`]) があれば初めの空白から引数の前までを
///   全て 0 にする (引数が無ければ後ろの空白は残る、guest/pathgrid.h の `   `) @test(sake::guests pathgridw::the_default_host_matches_windows) @test(sake::guests pathgrid::the_default_host_matches_windows) @kani(path_remove_args_never_panics)
#[flux_rs::spec(fn(Form, &[u16], &mut Buffer))]
pub fn remove_args(form: Form, s: &[u16], buffer: &mut Buffer) {
    let Some(space) = first_bare_space(form, s) else { return };
    let args = get_args(form, s);
    let end = if args < s.len() { args } else { space.saturating_add(1) };
    let mut place = space;
    while place < end {
        buffer.set(place, NUL);
        place = place.saturating_add(1);
    }
}

/// PathQuoteSpaces: 空白があれば `"` で囲む。囲めば真。
///
/// # 契約
/// - 後: 字の頭に空白があり、長さ + 3 が MAX_PATH より小さければ、`"`・文字列・`"`・0 を書いて真。他は偽で変えない @test(sake::guests pathgridw::the_default_host_matches_windows) @test(sake::guests pathgrid::the_default_host_matches_windows) @kani(path_quote_spaces_never_panics)
#[flux_rs::spec(fn(Form, &[u16], &mut Buffer) -> bool)]
#[must_use]
pub fn quote_spaces(form: Form, s: &[u16], buffer: &mut Buffer) -> bool {
    if find_head(form.walk(), s, 0, SPACE).is_none() || s.len().saturating_add(3) >= MAX_PATH {
        return false;
    }
    let mut quoted = vec![QUOTE];
    quoted.extend_from_slice(s);
    quoted.extend_from_slice(&[QUOTE, NUL]);
    buffer.put(0, &quoted);
    true
}

/// PathAddExtension: 拡張子が無ければ `ext` を足す。足せば真。
///
/// # 契約
/// - 後: 拡張子 ([`find_extension`]) があるか、長さと `ext` の長さの和が MAX_PATH 以上なら偽で変えない。他は終わりに `ext` と 0 を書いて真 @test(sake::guests pathgridw::the_default_host_matches_windows) @test(sake::guests pathgrid::the_default_host_matches_windows) @kani(path_add_extension_never_panics)
#[flux_rs::spec(fn(Form, &[u16], &[u16], &mut Buffer) -> bool)]
#[must_use]
pub fn add_extension(form: Form, s: &[u16], ext: &[u16], buffer: &mut Buffer) -> bool {
    if find_extension(form, s) < s.len() || s.len().saturating_add(ext.len()) >= MAX_PATH {
        return false;
    }
    let mut tail = ext.to_vec();
    tail.push(NUL);
    buffer.put(s.len(), &tail);
    true
}

/// PathRenameExtension: 拡張子を `ext` に替える (無ければ足す)。替えれば真。
///
/// # 契約
/// - 後: 拡張子の位置と `ext` の長さの和が MAX_PATH 以上なら偽で変えない。他は拡張子の位置から `ext` と 0 を書いて真 @test(sake::guests pathgridw::the_default_host_matches_windows) @test(sake::guests pathgrid::the_default_host_matches_windows) @kani(path_rename_extension_never_panics)
#[flux_rs::spec(fn(Form, &[u16], &[u16], &mut Buffer) -> bool)]
#[must_use]
pub fn rename_extension(form: Form, s: &[u16], ext: &[u16], buffer: &mut Buffer) -> bool {
    let dot = find_extension(form, s);
    if dot.saturating_add(ext.len()) >= MAX_PATH {
        return false;
    }
    let mut tail = ext.to_vec();
    tail.push(NUL);
    buffer.put(dot, &tail);
    true
}
