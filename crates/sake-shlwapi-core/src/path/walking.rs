//! 文字の列を字の頭で歩く。

use super::*;

/// 位置 `i` の単位 (文字列の外は終わりの 0)。
///
/// # 契約
/// - 後: `i` が長さより小さければその単位、他は 0 @kani(path_remove_file_spec_never_panics)
pub(super) fn at(s: &[u16], i: usize) -> u16 {
    s.get(i).copied().absent(Absent::PastEnd, NUL)
}

/// 位置 `t` で切る: `t` を 0 にし、前の字が `\` でその前までが根だけでなければ、それも 0 にする
/// (UNC の根の終わりで切ると 0 が二つ並ぶ、guest/pathgrid.h の `\\server\share\dir\file` の str)。
///
/// # 契約
/// - 前: `t` は文字列の長さ以下 @caller
/// - 後: `t` は 0。前の字の頭が `\` で `..t` が根だけでなければそれも 0 @test(sake::guests pathgridw::the_default_host_matches_windows)
#[flux_rs::spec(fn(Form, &[u16], &mut Buffer, usize))]
pub(super) fn cut_trimmed(form: Form, s: &[u16], buffer: &mut Buffer, t: usize) {
    buffer.set(t, NUL);
    if let Some(before) = head_before(form.walk(), s, t)
        && at(s, before) == BACKSLASH
        && !root_only(form, s.get(..t).absent(Absent::PastEnd, s))
    {
        buffer.set(before, NUL);
    }
}

/// `limit` より前の最後の字の頭 (前の字の位置)。
///
/// # 契約
/// - 後: 0 から [`step`] で歩いた頭のうち `limit` より小さい最後のもの @kani(path_remove_file_spec_never_panics)
/// - 拒む: 空の文字列か `limit` が 0 なら `None`
pub(super) fn head_before(walk: Walk, s: &[u16], limit: usize) -> Option<usize> {
    let mut found = None;
    let mut place = 0usize;
    while place < s.len() && place < limit {
        found = Some(place);
        place = step(walk, s, place);
    }
    found
}

/// 位置 `place` の字の次の字の頭 (`Walk::Paired(_)` では 932 の先頭のバイトと次の単位を一つの字とする。次が終わりなら 1 単位)。
/// 字の頭を、確保なしに 0 から [`step`] で歩く (Kani が繰り返しを文字列の長さで止められる)。
///
/// # 契約
/// - 後: `place` より大きく、`place + 2` 以下 @kani(path_remove_file_spec_never_panics)
pub(super) fn step(walk: Walk, s: &[u16], place: usize) -> usize {
    let width = match walk {
        Walk::Paired(lead) if u8::try_from(at(s, place)).is_ok_and(lead) && place.saturating_add(1) < s.len() => 2,
        Walk::Paired(_) | Walk::Single => 1,
    };
    place.saturating_add(width)
}

/// `from` 以後の字の頭で、単位が `unit` の初めのもの。
///
/// # 契約
/// - 拒む: そのような字の頭が無ければ `None`
/// - 後: 0 から [`step`] で歩いた頭のうち `from` 以上で `unit` の初めのもの @kani(path_find_next_component_never_panics)
pub(super) fn find_head(walk: Walk, s: &[u16], from: usize, unit: u16) -> Option<usize> {
    let mut place = 0usize;
    while place < s.len() {
        if place >= from && at(s, place) == unit {
            return Some(place);
        }
        place = step(walk, s, place);
    }
    None
}

/// `from` 以上 `to` 未満の字の頭で、単位が `unit` の最後のものと、その数。
///
/// # 契約
/// - 後: 0 から [`step`] で歩いた頭のうち範囲の中で `unit` のものの最後 (無ければ `None`) と数 @kani(path_remove_file_spec_never_panics)
pub(super) fn heads_of(walk: Walk, s: &[u16], from: usize, to: usize, unit: u16) -> (Option<usize>, usize) {
    let mut place = 0usize;
    let mut last = None;
    let mut count = 0usize;
    while place < s.len() && place < to {
        if place >= from && at(s, place) == unit {
            last = Some(place);
            count = count.saturating_add(1);
        }
        place = step(walk, s, place);
    }
    (last, count)
}

/// 区切り (`\` と `/`) か。
///
/// # 契約
/// - 後: `\` か `/` なら真 @kani(path_find_file_name_never_panics)
pub(super) const fn separator(unit: u16) -> bool {
    unit == BACKSLASH || unit == SLASH
}

/// 位置 `i` から続く空白の数。
///
/// # 契約
/// - 後: `i` から空白でない単位か終わりまでの単位の数 @kani(path_remove_blanks_never_panics)
pub(super) fn spaces_from(s: &[u16], i: usize) -> usize {
    let mut place = i;
    while place < s.len() && at(s, place) == SPACE {
        place = place.saturating_add(1);
    }
    place.saturating_sub(i)
}
