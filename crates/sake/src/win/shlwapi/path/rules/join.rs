//! 道筋をつなぎ、`.` と `..` を畳む規則 (PathCanonicalize・PathCombine・PathAppend)。
//!
//! 規則は Windows 実機の格子 (guest/pathjoin.h: 4 字の長さ 0〜5 の全ての文字列と、5 字の長さ 0〜2 の文字列の全ての組、手で選んだ
//! 文字列の組) から決めた。関数は部分を一つ書くたびに終わりの 0 を書き、`..` で戻っても前に書いた単位を消さないので、終わりの
//! 0 より後ろに残る単位まで同じになるように、書く順もそのまま写す。

use super::{BACKSLASH, Buffer, COLON, DOT, Form, MAX_PATH, NUL, at, head_before, heads_of, is_unc, step, strip_to_root};
use super::root::{VOLUME_END, alpha, prefixed_disk, prefixed_unc, prefixed_volume, question, root_drive_at, starts};

/// `*` (この後ろの終わりの `.` は落とさない)。
const STAR: u16 = 0x2A;
/// 一つの部分の長さの上限。
const LONGEST_PART: usize = 256;

/// 道筋の部分の種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::win::shlwapi::path) enum Part {
    /// `.`。
    Here,
    /// `..`。
    Up,
    /// 他の名前 (空も含む)。
    Name,
}

/// 部分 `part` の種類。
///
/// # 契約
/// - 後: `.` は `Here`、`..` は `Up`、他は `Name` @kani(path_part_bounds)
///
/// 篩型で絞らない: 部分はどの長さでも (比べるだけ)
#[flux_rs::spec(fn(&[u16]) -> Part)]
pub(in crate::win::shlwapi::path) const fn part_of(part: &[u16]) -> Part {
    match part {
        [DOT] => Part::Here,
        [DOT, DOT] => Part::Up,
        _ => Part::Name,
    }
}

/// `from` (字の頭) 以後の初めの `\` の位置。無ければ文字列の長さ。
///
/// # 契約
/// - 後: `from` から [`step`] で歩いた頭のうち `\` の初めのもの、無ければ長さ @kani(path_part_bounds)
///
/// 篩型で絞らない: 位置はどの値でも (歩くだけ)
#[flux_rs::spec(fn(Form, &[u16], usize) -> usize)]
pub(in crate::win::shlwapi::path) fn part_end(form: Form, s: &[u16], from: usize) -> usize {
    let mut place = from;
    while place < s.len() && at(s, place) != BACKSLASH {
        place = step(form.walk(), s, place);
    }
    place.min(s.len())
}

/// 書いた道筋の初めの `n` 単位 (書いた分だけ)。
///
/// # 契約
/// - 後: バッファの初めの `n` 単位 (書いた分より長ければ書いた分) @kani(path_step_back_bounds)
///
/// 篩型で絞らない: 長さはどの値でも (書いた分に限る)
#[flux_rs::spec(fn(&Buffer, usize) -> &[u16])]
fn written(buffer: &Buffer, n: usize) -> &[u16] {
    buffer.units().get(..n).unwrap_or(buffer.units())
}

/// `..` で戻らず、`.` で前の `\` を消さない根か (`\`・`\\`・根のドライブの文字の `X:\`、W の `\\?\Volume{GUID}\`)。
///
/// # 契約
/// - 後: どれかの形なら真 @kani(path_bare_root_forms) @test(sake::guests pathpfxw::the_default_host_matches_windows)
///
/// 篩型で絞らない: 文字列はどの長さでも (比べるだけ)
#[flux_rs::spec(fn(Form, &[u16]) -> bool)]
pub(in crate::win::shlwapi::path) fn bare_root(form: Form, s: &[u16]) -> bool {
    match s {
        [BACKSLASH] | [BACKSLASH, BACKSLASH] => true,
        [_, COLON, BACKSLASH] => root_drive_at(form, s),
        _ => s.len() == VOLUME_END.saturating_add(1) && at(s, VOLUME_END) == BACKSLASH && prefixed_volume(form, s),
    }
}

/// 書いた `n` 単位から最後の部分の前の `\` を外し (`up` なら最後の部分も外し)、残った長さを返す。
///
/// # 契約
/// - 後: 終わりの字の頭が `\` ならそれを外す。`up` ならさらに最後の `\` の前まで (無ければ 0) @kani(path_step_back_bounds)
///
/// 篩型で絞らない: 長さはどの値でも (書いた分に限る)
#[flux_rs::spec(fn(Form, &Buffer, usize, bool) -> usize)]
pub(in crate::win::shlwapi::path) fn step_back(form: Form, buffer: &Buffer, n: usize, up: bool) -> usize {
    let last = |n: usize| heads_of(form.walk(), written(buffer, n), 0, n, BACKSLASH).0;
    let kept = match last(n) {
        Some(slash) if slash.saturating_add(1) == n => slash,
        Some(_) | None => n,
    };
    if up { last(kept).unwrap_or(0) } else { kept }
}

/// W の `\\?\X:` と `\\?\UNC\` の接頭辞を外した道筋。
///
/// # 契約
/// - 後: W の `\\?\X:` は `X:` から、`\\?\UNC\` は `\\` とその後ろ。他はそのまま @test(sake::guests pathjoinw::the_default_host_matches_windows) @test(sake::guests pathpfxw::the_default_host_matches_windows)
///
/// 篩型で絞らない: 文字列はどの長さでも (写すだけ)
#[flux_rs::spec(fn(Form, &[u16]) -> Vec<u16>)]
fn plain(form: Form, path: &[u16]) -> Vec<u16> {
    if prefixed_disk(form, path) {
        return path.get(4..).unwrap_or_default().to_vec();
    }
    if prefixed_unc(form, path) {
        let mut plain = vec![BACKSLASH, BACKSLASH];
        plain.extend_from_slice(path.get(8..).unwrap_or_default());
        return plain;
    }
    path.to_vec()
}

/// PathCanonicalize: `path` の `.` と `..` を畳んで `out` の初めから書く。書ければ真。
///
/// # 契約
/// - 変える: out
/// - 前: `out` は空か、出力の先の今の中身 @caller
/// - 後: 部分を順に写す。`.` は前の `\` を外し、`..` は前の部分も外す。[`bare_root`] ではどちらも後ろの `\` ごと飛ばす
///   (A の `\\?` で始まらない `\\名前` の `..` は `\\` まで戻って後ろの `\` を飛ばす)。終わりの `.` は、前が `*` でなければ落とす。空になれば `\`、`X:` だけ
///   (A は ASCII の英字だけ) なら `X:\`。256 単位より長い部分があれば先頭を 0 にして偽、MAX_PATH に収まらない
///   部分は収まる所まで書いてから先頭を 0 にして偽
///   (収まらない `\` は、W は偽、A は書かずに続ける) @test(sake::guests pathjoin::the_default_host_matches_windows) @test(sake::guests pathjoinw::the_default_host_matches_windows) @test(sake::guests pathjoin_matches_japanese_windows) @kani(path_step_back_bounds)
///
/// 篩型で絞らない: 文字列はどの長さでも (歩くだけ)
#[flux_rs::spec(fn(Form, &[u16], &mut Buffer) -> bool)]
pub(crate) fn canonicalize(form: Form, path: &[u16], out: &mut Buffer) -> bool {
    let path = plain(form, path);
    let mut n = 0usize;
    let mut i = 0usize;
    loop {
        let end = part_end(form, &path, i);
        let part = path.get(i..end).unwrap_or_default();
        let more = end < path.len();
        i = end.saturating_add(1);
        let kind = part_of(part);
        // 後ろの `\` を書くか。根で飛ばした `.` と `..` の後ろは書かない。
        let mut slash = more;
        match kind {
            Part::Here | Part::Up if n == 0 || bare_root(form, written(out, n)) => slash = false,
            Part::Here | Part::Up => {
                n = step_back(form, out, n, kind == Part::Up);
                if !form.prefixes() && kind == Part::Up && n == 1 && written(out, 2) == [BACKSLASH, BACKSLASH] && !question(out.units()) {
                    n = 2;
                    slash = false;
                }
            }
            Part::Name => {
                if part.len() > LONGEST_PART {
                    out.set(0, NUL);
                    return false;
                }
                if n.saturating_add(part.len()) >= MAX_PATH {
                    let room = MAX_PATH.saturating_sub(1).saturating_sub(n);
                    out.put(n, part.get(..room).unwrap_or(part));
                    out.set(n.saturating_add(room), NUL);
                    out.set(0, NUL);
                    return false;
                }
                out.put(n, part);
                n = n.saturating_add(part.len());
            }
        }
        out.set(n, NUL);
        if slash {
            if n.saturating_add(1) < MAX_PATH {
                out.put(n, &[BACKSLASH, NUL]);
                n = n.saturating_add(1);
            } else if form.prefixes() {
                out.set(0, NUL);
                return false;
            }
        }
        if !more {
            break;
        }
    }
    while let Some(last) = head_before(form.walk(), written(out, n), n)
        && last.saturating_add(1) == n
        && at(out.units(), last) == DOT
        && !(last > 0 && at(out.units(), last.saturating_sub(1)) == STAR)
    {
        n = last;
        out.set(n, NUL);
    }
    if n == 0 {
        out.put(0, &[BACKSLASH, NUL]);
    } else if n == 2 && at(out.units(), 1) == COLON && (form.prefixes() || alpha(at(out.units(), 0))) {
        out.put(2, &[BACKSLASH, NUL]);
    }
    true
}

/// `left` の後ろに `\` を一つ挟んで `right` を並べる。
///
/// # 契約
/// - 後: `left` の最後の字が `\` ならそのまま、他は `\` を足して `right` を続ける @kani(path_combine_joins)
///
/// 篩型で絞らない: 文字列はどの長さでも (写すだけ)
#[flux_rs::spec(fn(Form, &[u16], &[u16]) -> Vec<u16>)]
pub(in crate::win::shlwapi::path) fn joined(form: Form, left: &[u16], right: &[u16]) -> Vec<u16> {
    let mut whole = left.to_vec();
    let closed = head_before(form.walk(), left, left.len()).is_some_and(|last| at(left, last) == BACKSLASH);
    if !closed {
        whole.push(BACKSLASH);
    }
    whole.extend_from_slice(right);
    whole
}

/// PathCombine が左の道筋の下に置く相対の道筋か (W の根のドライブの文字は PathIsRelativeW より広い)。
///
/// # 契約
/// - 後: `\` と根のドライブの文字の `X:` で始まらなければ真 @kani(path_combine_joins) @test(sake::guests pathpfxw::the_default_host_matches_windows)
///
/// 篩型で絞らない: 文字列はどの長さでも (比べるだけ)
#[flux_rs::spec(fn(Form, &[u16]) -> bool)]
pub(in crate::win::shlwapi::path) fn below(form: Form, s: &[u16]) -> bool {
    !(at(s, 0) == BACKSLASH || root_drive_at(form, s))
}

/// PathCombine: `left` の下の `right` を `out` の初めから書く。書ければ真。
///
/// # 契約
/// - 変える: out
/// - 前: `out` は空か、出力の先の今の中身 @caller
/// - 後: 片方が空なら他方、`right` が相対なら `\` でつなぎ、`\` 一つで始まれば `left` の根 (無ければ先頭を 0 にして偽) につなぎ、
///   他は `right` だけを、[`canonicalize`] で畳む @test(sake::guests pathjoin::the_default_host_matches_windows) @test(sake::guests pathjoinw::the_default_host_matches_windows) @test(sake::guests pathjoin_matches_japanese_windows) @kani(path_combine_joins)
///
/// 篩型で絞らない: 文字列はどの長さでも (写すだけ)
#[flux_rs::spec(fn(Form, &[u16], &[u16], &mut Buffer) -> bool)]
pub(crate) fn combine(form: Form, left: &[u16], right: &[u16], out: &mut Buffer) -> bool {
    let whole = if right.is_empty() {
        left.to_vec()
    } else if left.is_empty() {
        right.to_vec()
    } else if below(form, right) {
        joined(form, left, right)
    } else if at(right, 0) == BACKSLASH && at(right, 1) != BACKSLASH {
        let mut root = Buffer::new(left);
        if !strip_to_root(form, left, &mut root) {
            out.set(0, NUL);
            return false;
        }
        let kept = root.units().iter().position(|&unit| unit == NUL).unwrap_or(0);
        joined(form, written(&root, kept), right.get(1..).unwrap_or_default())
    } else {
        right.to_vec()
    };
    canonicalize(form, &whole, out)
}

/// PathAppend が足す道筋 `more` の、左の道筋につなぐ部分。
///
/// # 契約
/// - 後: UNC (W は `\\?\` で始まる名前も) はそのまま、他は初めの `\` を全て外したもの @kani(path_append_names) @test(sake::guests pathjoin::the_default_host_matches_windows)
///
/// 篩型で絞らない: 文字列はどの長さでも (先頭を外すだけ)
#[flux_rs::spec(fn(Form, &[u16]) -> &[u16])]
pub(in crate::win::shlwapi::path) fn appended(form: Form, more: &[u16]) -> &[u16] {
    if is_unc(form, more) || (form.prefixes() && starts(more, b"\\\\?\\", false)) {
        return more;
    }
    let names = more.iter().position(|&unit| unit != BACKSLASH).unwrap_or(more.len());
    more.get(names..).unwrap_or_default()
}

/// PathAppend: `left` の下の `more` を `out` の初めから書く。書ければ真。
///
/// # 契約
/// - 変える: out
/// - 前: `out` は `left` と終わりの 0 @caller
/// - 後: [`appended`] を [`combine`] する @test(sake::guests pathjoin::the_default_host_matches_windows) @test(sake::guests pathjoinw::the_default_host_matches_windows) @test(sake::guests pathjoin_matches_japanese_windows) @kani(path_append_names)
///
/// 篩型で絞らない: 文字列はどの長さでも (写すだけ)
#[flux_rs::spec(fn(Form, &[u16], &[u16], &mut Buffer) -> bool)]
pub(crate) fn append(form: Form, left: &[u16], more: &[u16], out: &mut Buffer) -> bool {
    combine(form, left, appended(form, more), out)
}
