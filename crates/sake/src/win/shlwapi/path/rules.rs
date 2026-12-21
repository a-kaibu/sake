//! shlwapi のパスの関数の規則 (ゲストのメモリに触れない純な関数)。
//!
//! 規則は Windows 実機の格子 (guest/pathgrid.h: 6 字 × 長さ 0〜4 の全ての文字列と手で選んだ文字列を 24 種の関数に通した
//! 出力、guest/pathgrid.golden・pathgridw.golden・pathgrid.ja-golden) から決めた。A の関数は `\\?\` の接頭辞を知らない
//! (W だけが `\\?\C:`・`\\?\UNC\` を根として扱う)。どの関数も、終わりの 0 を含めたバッファ ([`Buffer`]) を書き換える。
//!
//! 文字は単位 (A はバイト、W は UTF-16 の単位) の列で、A の 932 では先頭のバイトと次のバイトを一つの字として歩く
//! ([`Walk`])。区切りの `\` (0x5C) は 2 バイトの字の 2 バイト目にも現れるので、字の頭だけを区切りとして見る。

use crate::run::CodePage;
use crate::win::kernel32::codepage::cp932;

/// `\`。
const BACKSLASH: u16 = 0x5C;
/// `/`。
const SLASH: u16 = 0x2F;
/// `:`。
const COLON: u16 = 0x3A;
/// `.`。
const DOT: u16 = 0x2E;
/// 空白。
const SPACE: u16 = 0x20;
/// `"`。
const QUOTE: u16 = 0x22;
/// `?`。
const QUESTION: u16 = 0x3F;
/// 終わりの 0。
const NUL: u16 = 0;
/// MAX_PATH (終わりの 0 を含む単位の数の上限)。
pub(super) const MAX_PATH: usize = 260;

/// 文字列の形 (どの関数の族か)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Form {
    /// W の関数 (UTF-16 の単位、`\\?\` の接頭辞を根として扱う)。
    Wide,
    /// A の関数 (バイト、既定の ANSI コードページで字を歩く。`\\?\` は知らない)。
    Ansi(CodePage),
}

/// 字の歩き方 (A の 932 は先頭のバイトと次のバイトで一つの字)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Walk {
    /// どの単位も一つの字。
    Single,
    /// 932 の先頭のバイトは、次の単位が終わりの 0 でなければ 2 単位の字。
    Japanese,
}

impl Form {
    /// 字の歩き方。
    ///
    /// # 契約
    /// - 後: A の 932 だけが 2 単位の字を持つ @test(sake::guests pathgrid_matches_japanese_windows)
    ///
    /// 篩型で絞らない: 列挙子を写すだけ
    #[flux_rs::spec(fn(Self) -> Walk)]
    const fn walk(self) -> Walk {
        match self {
            Form::Ansi(CodePage::Japanese) => Walk::Japanese,
            Form::Ansi(CodePage::Western) | Form::Wide => Walk::Single,
        }
    }

    /// `\\?\` の接頭辞を根として扱うか (W だけ)。
    ///
    /// # 契約
    /// - 後: W なら真 @test(sake::guests pathgridw::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 列挙子を写すだけ
    #[flux_rs::spec(fn(Self) -> bool)]
    const fn prefixes(self) -> bool {
        matches!(self, Form::Wide)
    }
}

/// 関数が書き換えるバッファ: 文字列と終わりの 0 (関数はその先へも書く)。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Buffer {
    /// 今の中身 (初めは文字列と終わりの 0)。
    units: Vec<u16>,
}

impl Buffer {
    /// 文字列 `text` (終わりの 0 を含めない) のバッファ。
    ///
    /// # 契約
    /// - 後: 中身は `text` と終わりの 0 @test(sake win::shlwapi::path::rules::tests::the_rules_match_the_windows_grids)
    ///
    /// 篩型で絞らない: 文字列はどの長さでも (写すだけ)
    #[flux_rs::spec(fn(&[u16]) -> Self)]
    pub(crate) fn new(text: &[u16]) -> Self {
        let mut units = text.to_vec();
        units.push(NUL);
        Buffer { units }
    }

    /// 今の中身 (書いた所まで)。
    ///
    /// # 契約
    /// - 後: 初めの文字列と終わりの 0 の長さ以上の単位の列 @test(sake win::shlwapi::path::rules::tests::the_rules_match_the_windows_grids)
    ///
    /// 篩型で絞らない: 借りるだけ
    #[flux_rs::spec(fn(&Self) -> &[u16])]
    pub(crate) fn units(&self) -> &[u16] {
        &self.units
    }

    /// 位置 `at` の単位を `unit` にする (今の長さより先なら、間を変えずに伸ばす位置は無いので、続く位置だけを許す)。
    ///
    /// # 契約
    /// - 前: `at` は今の長さ以下 @caller
    /// - 後: `at` の単位は `unit` (今の長さなら一つ伸びる) @test(sake win::shlwapi::path::rules::tests::the_rules_match_the_windows_grids)
    ///
    /// 篩型で絞らない: 位置は呼ぶ側が文字列の中か直後に限る
    #[flux_rs::spec(fn(&mut Self, usize, u16))]
    fn set(&mut self, at: usize, unit: u16) {
        if let Some(slot) = self.units.get_mut(at) {
            *slot = unit;
        } else if at == self.units.len() {
            self.units.push(unit);
        }
    }

    /// 位置 `at` から列 `units` を書く。
    ///
    /// # 契約
    /// - 前: `at` は今の長さ以下 @caller
    /// - 後: `at` から `units` が並ぶ @test(sake win::shlwapi::path::rules::tests::the_rules_match_the_windows_grids)
    ///
    /// 篩型で絞らない: 位置は呼ぶ側が文字列の中か直後に限る
    #[flux_rs::spec(fn(&mut Self, usize, &[u16]))]
    fn put(&mut self, at: usize, units: &[u16]) {
        let mut place = at;
        for &unit in units {
            self.set(place, unit);
            place = place.saturating_add(1);
        }
    }
}

/// 位置 `i` の単位 (文字列の外は終わりの 0)。
///
/// # 契約
/// - 後: `i` が長さより小さければその単位、他は 0 @kani(path_rules_never_panic)
///
/// 篩型で絞らない: 位置はどの値でも (外は 0)
#[flux_rs::spec(fn(&[u16], usize) -> u16)]
fn at(s: &[u16], i: usize) -> u16 {
    s.get(i).copied().unwrap_or(NUL)
}

/// ASCII の英字か (ドライブの文字。é や全角の英字は入らない、guest/pathgrid.h の手で選んだ文字列)。
///
/// # 契約
/// - 後: A-Z か a-z なら真 @kani(path_rules_never_panic)
///
/// 篩型で絞らない: 単位はどの値でも (比べるだけ)
#[flux_rs::spec(fn(u16) -> bool)]
const fn alpha(unit: u16) -> bool {
    matches!(unit, 0x41..=0x5A | 0x61..=0x7A)
}

/// 位置 `i` から `X:` (X は ASCII の英字) か。
///
/// # 契約
/// - 後: `i` の単位が英字で次が `:` なら真 @kani(path_rules_never_panic)
///
/// 篩型で絞らない: 位置はどの値でも (外は 0)
#[flux_rs::spec(fn(&[u16], usize) -> bool)]
fn drive_at(s: &[u16], i: usize) -> bool {
    alpha(at(s, i)) && at(s, i.saturating_add(1)) == COLON
}

/// 文字列 `s` が ASCII の `prefix` で始まるか (`fold` なら英字の大小を区別しない)。
///
/// # 契約
/// - 後: 先頭の `prefix` の長さの単位が `prefix` と等しい (`fold` なら ASCII の大文字を小文字にして) @kani(path_rules_never_panic)
///
/// 篩型で絞らない: 文字列はどの長さでも (比べるだけ)
#[flux_rs::spec(fn(&[u16], &[u8], bool) -> bool)]
fn starts(s: &[u16], prefix: &[u8], fold: bool) -> bool {
    let low = |unit: u16| if fold && matches!(unit, 0x41..=0x5A) { unit.saturating_add(0x20) } else { unit };
    prefix.iter().enumerate().all(|(i, &byte)| low(at(s, i)) == low(u16::from(byte)) && at(s, i) != NUL)
}

/// `\\?\UNC\` で始まる (W だけが扱う)。
///
/// # 契約
/// - 後: W で、大小を区別せずに `\\?\UNC\` で始まれば真 @test(sake::guests pathgridw::the_default_host_matches_windows)
///
/// 篩型で絞らない: 文字列はどの長さでも (比べるだけ)
#[flux_rs::spec(fn(Form, &[u16]) -> bool)]
fn prefixed_unc(form: Form, s: &[u16]) -> bool {
    form.prefixes() && starts(s, b"\\\\?\\unc\\", true)
}

/// `\\?\X:` で始まる (W だけが扱う)。
///
/// # 契約
/// - 後: W で、`\\?\` に続いて英字と `:` なら真 @test(sake::guests pathgridw::the_default_host_matches_windows)
///
/// 篩型で絞らない: 文字列はどの長さでも (比べるだけ)
#[flux_rs::spec(fn(Form, &[u16]) -> bool)]
fn prefixed_disk(form: Form, s: &[u16]) -> bool {
    form.prefixes() && starts(s, b"\\\\?\\", false) && drive_at(s, 4)
}

/// `\\?` で始まる。
///
/// # 契約
/// - 後: 先頭の 3 単位が `\\?` なら真 @kani(path_rules_never_panic)
///
/// 篩型で絞らない: 文字列はどの長さでも (比べるだけ)
#[flux_rs::spec(fn(&[u16]) -> bool)]
fn question(s: &[u16]) -> bool {
    at(s, 0) == BACKSLASH && at(s, 1) == BACKSLASH && at(s, 2) == QUESTION
}

/// `\\` で始まり、3 単位目が `?` でない (UNC の名前)。
///
/// # 契約
/// - 後: `\\` で始まり `\\?` でなければ真 @kani(path_rules_never_panic)
///
/// 篩型で絞らない: 文字列はどの長さでも (比べるだけ)
#[flux_rs::spec(fn(&[u16]) -> bool)]
fn plain_unc(s: &[u16]) -> bool {
    at(s, 0) == BACKSLASH && at(s, 1) == BACKSLASH && at(s, 2) != QUESTION
}

/// 位置 `i` 以後の字の頭の次の `\` の後ろへ (無ければ終わり。932 の 2 バイトの字の 2 バイト目の 0x5C は区切りでない、
/// guest/pathgrid.ja-golden の `\\L\`)。
///
/// # 契約
/// - 後: `i` 以後の初めの字の頭の `\` の次の位置と真、無ければ文字列の長さと偽 @test(sake win::shlwapi::path::rules::tests::the_rules_match_the_windows_grids) @kani(path_rules_never_panic)
///
/// 篩型で絞らない: 位置はどの値でも (終わりで止まる)
#[flux_rs::spec(fn(Form, &[u16], usize) -> (bool, usize))]
fn next_segment(form: Form, s: &[u16], i: usize) -> (bool, usize) {
    match heads(form.walk(), s).into_iter().find(|&place| place >= i && at(s, place) == BACKSLASH) {
        Some(place) => (true, place.saturating_add(1)),
        None => (false, s.len()),
    }
}

/// 根の終わりの印 (根の最後の単位の位置)。根が無ければ `None`。
///
/// # 契約
/// - 後: `\\?\UNC\` は 7、`\\?\X:` は `\` が続けば 6 で他は 5、`\\` は 1、`\` は 0、`X:` は `\` が続けば 2 で他は 1 @test(sake::guests pathgridw::the_default_host_matches_windows)
///
/// 篩型で絞らない: 文字列はどの長さでも (比べるだけ)
#[flux_rs::spec(fn(Form, &[u16]) -> Option<usize>)]
fn root_mark(form: Form, s: &[u16]) -> Option<usize> {
    if prefixed_unc(form, s) {
        return Some(7);
    }
    if prefixed_disk(form, s) {
        return Some(if at(s, 6) == BACKSLASH { 6 } else { 5 });
    }
    if at(s, 0) == BACKSLASH {
        return Some(if at(s, 1) == BACKSLASH { 1 } else { 0 });
    }
    if drive_at(s, 0) {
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
fn root_only(form: Form, s: &[u16]) -> bool {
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
/// - 後: 根の印の次の位置。UNC はサーバーと (空でなければ) 共有の名前の後ろ @test(sake::guests pathgridw::the_default_host_matches_windows)
///
/// 篩型で絞らない: 文字列はどの長さでも (比べるだけ)
#[flux_rs::spec(fn(Form, &[u16]) -> Option<usize>)]
fn after_root(form: Form, s: &[u16]) -> Option<usize> {
    if s.is_empty() || (question(s) && !prefixed_unc(form, s) && !prefixed_disk(form, s)) {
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

/// 位置 `t` で切る: `t` を 0 にし、前の字が `\` でその前までが根だけでなければ、それも 0 にする
/// (UNC の根の終わりで切ると 0 が二つ並ぶ、guest/pathgrid.h の `\\server\share\dir\file` の str)。
///
/// # 契約
/// - 前: `t` は文字列の長さ以下 @caller
/// - 後: `t` は 0。前の字の頭が `\` で `..t` が根だけでなければそれも 0 @test(sake::guests pathgridw::the_default_host_matches_windows)
///
/// 篩型で絞らない: 位置は呼ぶ側が文字列の中に限る
#[flux_rs::spec(fn(Form, &[u16], &mut Buffer, usize))]
fn cut_trimmed(form: Form, s: &[u16], buffer: &mut Buffer, t: usize) {
    buffer.set(t, NUL);
    if let Some(before) = heads(form.walk(), s).into_iter().take_while(|&i| i < t).last()
        && at(s, before) == BACKSLASH
        && !root_only(form, s.get(..t).unwrap_or(s))
    {
        buffer.set(before, NUL);
    }
}

/// 字の頭の位置の並び (`Walk::Japanese` では 932 の先頭のバイトと次の単位を一つの字とする。次が終わりなら 1 単位)。
///
/// # 契約
/// - 後: 0 から始まり、頭は増え、全て長さより小さい @kani(path_rules_never_panic)
///
/// 篩型で絞らない: 文字列はどの長さでも (歩くだけ)
#[flux_rs::spec(fn(Walk, &[u16]) -> Vec<usize>)]
fn heads(walk: Walk, s: &[u16]) -> Vec<usize> {
    let mut found = Vec::new();
    let mut place = 0usize;
    while place < s.len() {
        found.push(place);
        let unit = at(s, place);
        let width = match walk {
            Walk::Japanese if u8::try_from(unit).is_ok_and(cp932::is_lead) && place.saturating_add(1) < s.len() => 2,
            Walk::Japanese | Walk::Single => 1,
        };
        place = place.saturating_add(width);
    }
    found
}

/// PathRemoveFileSpec: 最後の部分を消す。消せば真。
///
/// # 契約
/// - 後: 空なら偽で変えない。根 (W は `\\?\X:` も) の後ろの最後の `\` で切る (前の字も `\` ならそれも 0、それが UNC の根の
///   最後の `\` なら次の単位も 0)。`\` が無ければ根の後ろを 0 にし、根だけなら偽 @test(sake::guests pathgridw::the_default_host_matches_windows) @test(sake::guests pathgrid::the_default_host_matches_windows) @kani(path_rules_never_panic)
///
/// 篩型で絞らない: 文字列はどの長さでも (歩くだけ)
#[flux_rs::spec(fn(Form, &[u16], &mut Buffer) -> bool)]
pub(crate) fn remove_file_spec(form: Form, s: &[u16], buffer: &mut Buffer) -> bool {
    if s.is_empty() {
        return false;
    }
    let root = file_spec_root(form, s);
    let last = heads(form.walk(), s).into_iter().filter(|&i| i >= root && at(s, i) == BACKSLASH).next_back();
    if let Some(slash) = last
        && slash != root
    {
        buffer.set(slash, NUL);
        if let Some(before) = heads(form.walk(), s).into_iter().take_while(|&i| i < slash).last()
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
///
/// 篩型で絞らない: 文字列はどの長さでも (比べるだけ)
#[flux_rs::spec(fn(Form, &[u16]) -> usize)]
fn file_spec_root(form: Form, s: &[u16]) -> usize {
    let fixed = if prefixed_disk(form, s) {
        Some(6usize)
    } else if drive_at(s, 0) {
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

/// 区切り (`\` と `/`) か。
///
/// # 契約
/// - 後: `\` か `/` なら真 @kani(path_rules_never_panic)
///
/// 篩型で絞らない: 単位はどの値でも (比べるだけ)
#[flux_rs::spec(fn(u16) -> bool)]
const fn separator(unit: u16) -> bool {
    unit == BACKSLASH || unit == SLASH
}

/// PathFindFileName: ファイルの名前の初めの位置。
///
/// # 契約
/// - 後: 区切り (`\`・`/`、と区切りで分けた部分に一つだけある `:`) のうち、次の字が区切りでも終わりでもない最後のものの次の
///   位置。無ければ 0 @test(sake::guests pathgridw::the_default_host_matches_windows) @test(sake::guests pathgrid::the_default_host_matches_windows) @kani(path_rules_never_panic)
///
/// 篩型で絞らない: 文字列はどの長さでも (歩くだけ)
#[flux_rs::spec(fn(Form, &[u16]) -> usize)]
pub(crate) fn find_file_name(form: Form, s: &[u16]) -> usize {
    let heads = heads(form.walk(), s);
    let mut last = 0usize;
    for (n, &i) in heads.iter().enumerate() {
        let unit = at(s, i);
        let cuts = separator(unit) || (unit == COLON && lone_colon(form, s, i));
        let next = heads.get(n.saturating_add(1)).map_or(NUL, |&j| at(s, j));
        if cuts && next != NUL && !separator(next) {
            last = heads.get(n.saturating_add(1)).copied().unwrap_or(s.len());
        }
    }
    last
}

/// 位置 `i` の `:` が、区切り (`\`・`/`) で分けた部分の中の唯一の `:` か。
///
/// # 契約
/// - 後: `i` を含む部分 (前後の区切りの間) の字の頭の `:` の数が 1 なら真 @test(sake::guests pathgridw::the_default_host_matches_windows)
///
/// 篩型で絞らない: 文字列はどの長さでも (歩くだけ)
#[flux_rs::spec(fn(Form, &[u16], usize) -> bool)]
fn lone_colon(form: Form, s: &[u16], i: usize) -> bool {
    let heads = heads(form.walk(), s);
    let start = heads.iter().copied().filter(|&j| j < i && separator(at(s, j))).next_back().map_or(0, |j| j.saturating_add(1));
    let end = heads.iter().copied().find(|&j| j > i && separator(at(s, j))).unwrap_or(s.len());
    heads.iter().filter(|&&j| j >= start && j < end && at(s, j) == COLON).count() == 1
}

/// PathFindExtension: 拡張子の `.` の位置 (無ければ終わり)。
///
/// # 契約
/// - 後: 最後の `\` か空白より後ろの最後の `.` の位置、無ければ文字列の長さ @test(sake::guests pathgridw::the_default_host_matches_windows) @test(sake::guests pathgrid::the_default_host_matches_windows) @kani(path_rules_never_panic)
///
/// 篩型で絞らない: 文字列はどの長さでも (歩くだけ)
#[flux_rs::spec(fn(Form, &[u16]) -> usize)]
pub(crate) fn find_extension(form: Form, s: &[u16]) -> usize {
    let mut dot = None;
    for i in heads(form.walk(), s) {
        match at(s, i) {
            BACKSLASH | SPACE => dot = None,
            DOT => dot = Some(i),
            _ => {}
        }
    }
    dot.unwrap_or(s.len())
}

/// 最後の字の頭 (空なら 0)。
///
/// # 契約
/// - 後: 字の頭の最後、空なら 0 @kani(path_rules_never_panic)
///
/// 篩型で絞らない: 文字列はどの長さでも (歩くだけ)
#[flux_rs::spec(fn(Form, &[u16]) -> usize)]
fn last_head(form: Form, s: &[u16]) -> usize {
    heads(form.walk(), s).last().copied().unwrap_or(0)
}

/// PathIsRoot。
///
/// # 契約
/// - 後: [`root_only`]。A は `\\?` で始まれば偽 @test(sake::guests pathgridw::the_default_host_matches_windows) @test(sake::guests pathgrid::the_default_host_matches_windows) @kani(path_rules_never_panic)
///
/// 篩型で絞らない: 文字列はどの長さでも (比べるだけ)
#[flux_rs::spec(fn(Form, &[u16]) -> bool)]
pub(crate) fn is_root(form: Form, s: &[u16]) -> bool {
    !(matches!(form, Form::Ansi(_)) && question(s)) && root_only(form, s)
}

/// PathRemoveBackslash: 最後の字が `\` で根だけでなければ 0 にする。最後の字の位置を返す。
///
/// # 契約
/// - 後: 最後の字の頭 (空なら 0) を返し、それが `\` で [`is_root`] が偽なら 0 にする @test(sake::guests pathgridw::the_default_host_matches_windows) @test(sake::guests pathgrid::the_default_host_matches_windows) @kani(path_rules_never_panic)
///
/// 篩型で絞らない: 文字列はどの長さでも (比べるだけ)
#[flux_rs::spec(fn(Form, &[u16], &mut Buffer) -> usize)]
pub(crate) fn remove_backslash(form: Form, s: &[u16], buffer: &mut Buffer) -> usize {
    let last = last_head(form, s);
    if at(s, last) == BACKSLASH && !is_root(form, s) {
        buffer.set(last, NUL);
    }
    last
}

/// PathAddBackslash: 最後の字が `\` でなければ `\` を足す。新しい終わりの位置を返す (長すぎれば `None`)。
///
/// # 契約
/// - 後: 長さ + 1 が MAX_PATH 以上 (259 単位以上、guest/pathgrid.h の `#259`) なら `None` で変えない。空なら 0。最後の字が `\` でなければ終わりに `\` と 0 を書いて
///   長さ + 1、他は長さ @test(sake::guests pathgridw::the_default_host_matches_windows) @test(sake::guests pathgrid::the_default_host_matches_windows) @kani(path_rules_never_panic)
///
/// 篩型で絞らない: 文字列はどの長さでも (比べるだけ)
#[flux_rs::spec(fn(Form, &[u16], &mut Buffer) -> Option<usize>)]
pub(crate) fn add_backslash(form: Form, s: &[u16], buffer: &mut Buffer) -> Option<usize> {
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
/// - 後: ファイルの名前が先頭でなければ、名前と終わりの 0 を先頭へ写す (後ろの単位はそのまま) @test(sake::guests pathgridw::the_default_host_matches_windows) @test(sake::guests pathgrid::the_default_host_matches_windows) @kani(path_rules_never_panic)
///
/// 篩型で絞らない: 文字列はどの長さでも (写すだけ)
#[flux_rs::spec(fn(Form, &[u16], &mut Buffer))]
pub(crate) fn strip_path(form: Form, s: &[u16], buffer: &mut Buffer) {
    let name = find_file_name(form, s);
    if name != 0 {
        let mut moved = s.get(name..).unwrap_or_default().to_vec();
        moved.push(NUL);
        buffer.put(0, &moved);
    }
}

/// PathIsRelative。
///
/// # 契約
/// - 後: 空なら真。`\` か `X:` (X は ASCII の英字) で始まれば偽、他は真 @test(sake::guests pathgridw::the_default_host_matches_windows) @test(sake::guests pathgrid::the_default_host_matches_windows) @kani(path_rules_never_panic)
///
/// 篩型で絞らない: 文字列はどの長さでも (比べるだけ)
#[flux_rs::spec(fn(&[u16]) -> bool)]
pub(crate) fn is_relative(s: &[u16]) -> bool {
    !(at(s, 0) == BACKSLASH || drive_at(s, 0))
}

/// PathIsUNC。
///
/// # 契約
/// - 後: `\\` で始まり、3 単位目が `?` でない (W は `\\?\UNC\` も) なら真 @test(sake::guests pathgridw::the_default_host_matches_windows) @test(sake::guests pathgrid::the_default_host_matches_windows) @kani(path_rules_never_panic)
///
/// 篩型で絞らない: 文字列はどの長さでも (比べるだけ)
#[flux_rs::spec(fn(Form, &[u16]) -> bool)]
pub(crate) fn is_unc(form: Form, s: &[u16]) -> bool {
    plain_unc(s) || prefixed_unc(form, s)
}

/// PathStripToRoot: 根だけを残す。根があれば真。
///
/// # 契約
/// - 後: 空なら偽で変えない。根が無ければ (A は `\\?` で始まるときも) 先頭を 0 にして偽。他は根の後ろで [`cut_trimmed`] して真 @test(sake::guests pathgridw::the_default_host_matches_windows) @test(sake::guests pathgrid::the_default_host_matches_windows) @kani(path_rules_never_panic)
///
/// 篩型で絞らない: 文字列はどの長さでも (比べるだけ)
#[flux_rs::spec(fn(Form, &[u16], &mut Buffer) -> bool)]
pub(crate) fn strip_to_root(form: Form, s: &[u16], buffer: &mut Buffer) -> bool {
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

/// PathSkipRoot: 根の後ろの位置 (無ければ `None`)。
///
/// # 契約
/// - 後: `X:` に `\` が続かなければ `None`、A の `\\?` は `None`、他は [`after_root`] @test(sake::guests pathgridw::the_default_host_matches_windows) @test(sake::guests pathgrid::the_default_host_matches_windows) @kani(path_rules_never_panic)
///
/// 篩型で絞らない: 文字列はどの長さでも (比べるだけ)
#[flux_rs::spec(fn(Form, &[u16]) -> Option<usize>)]
pub(crate) fn skip_root(form: Form, s: &[u16]) -> Option<usize> {
    if (drive_at(s, 0) && at(s, 2) != BACKSLASH) || (matches!(form, Form::Ansi(_)) && question(s)) {
        return None;
    }
    after_root(form, s)
}

/// PathFindNextComponent: 初めの `\` (続けば二つ目) の後ろ。`\` が無ければ終わり、空なら `None`。
///
/// # 契約
/// - 後: 空なら `None`。初めの字の頭の `\` の次 (それも `\` ならその次)、無ければ文字列の長さ @test(sake::guests pathgridw::the_default_host_matches_windows) @test(sake::guests pathgrid::the_default_host_matches_windows) @kani(path_rules_never_panic)
///
/// 篩型で絞らない: 文字列はどの長さでも (歩くだけ)
#[flux_rs::spec(fn(Form, &[u16]) -> Option<usize>)]
pub(crate) fn find_next_component(form: Form, s: &[u16]) -> Option<usize> {
    if s.is_empty() {
        return None;
    }
    let Some(slash) = heads(form.walk(), s).into_iter().find(|&i| at(s, i) == BACKSLASH) else { return Some(s.len()) };
    let after = slash.saturating_add(1);
    Some(if at(s, after) == BACKSLASH { after.saturating_add(1) } else { after })
}

/// PathGetDriveNumber: `X:` の X の番号 (A=0)、無ければ -1。W は `\\?\` を飛ばす。
///
/// # 契約
/// - 後: (W は `\\?\` の後ろの) 先頭が ASCII の英字と `:` なら 0 から 25、他は -1 @test(sake::guests pathgridw::the_default_host_matches_windows) @test(sake::guests pathgrid::the_default_host_matches_windows) @kani(path_rules_never_panic)
///
/// 篩型で絞らない: 文字列はどの長さでも (比べるだけ)
#[flux_rs::spec(fn(Form, &[u16]) -> i32)]
pub(crate) fn drive_number(form: Form, s: &[u16]) -> i32 {
    let start = if form.prefixes() && starts(s, b"\\\\?\\", false) { 4 } else { 0 };
    if !drive_at(s, start) {
        return -1;
    }
    let letter = at(s, start) | 0x20;
    i32::from(letter.saturating_sub(0x61))
}

/// PathRemoveExtension: 拡張子の `.` を 0 にする。
///
/// # 契約
/// - 後: [`find_extension`] が終わりでなければ、その位置を 0 にする @test(sake::guests pathgridw::the_default_host_matches_windows) @test(sake::guests pathgrid::the_default_host_matches_windows) @kani(path_rules_never_panic)
///
/// 篩型で絞らない: 文字列はどの長さでも (歩くだけ)
#[flux_rs::spec(fn(Form, &[u16], &mut Buffer))]
pub(crate) fn remove_extension(form: Form, s: &[u16], buffer: &mut Buffer) {
    let dot = find_extension(form, s);
    if dot < s.len() {
        buffer.set(dot, NUL);
    }
}

/// PathUnquoteSpaces: 両端の `"` を外す。外せば真。
///
/// # 契約
/// - 後: 先頭と最後の単位が `"` (一つの `"` だけでもよい) なら、間を先頭へ写して 0 を書き、元の最後の位置も 0 にして真。他は偽で変えない @test(sake::guests pathgridw::the_default_host_matches_windows) @test(sake::guests pathgrid::the_default_host_matches_windows) @kani(path_rules_never_panic)
///
/// 篩型で絞らない: 文字列はどの長さでも (写すだけ)
#[flux_rs::spec(fn(&[u16], &mut Buffer) -> bool)]
pub(crate) fn unquote_spaces(s: &[u16], buffer: &mut Buffer) -> bool {
    let Some(last) = s.len().checked_sub(1) else { return false };
    if at(s, 0) != QUOTE || at(s, last) != QUOTE {
        return false;
    }
    let mut inner = s.get(1..last).unwrap_or_default().to_vec();
    inner.push(NUL);
    buffer.put(0, &inner);
    buffer.set(last, NUL);
    true
}

/// PathRemoveBlanks: 先頭と最後の空白を除く。
///
/// # 契約
/// - 後: 空なら変えない。先頭の空白を飛ばした残りを先頭へ写して 0 を書き、残りの最後の空白の並びの初めも 0 にする @test(sake::guests pathgridw::the_default_host_matches_windows) @test(sake::guests pathgrid::the_default_host_matches_windows) @kani(path_rules_never_panic)
///
/// 篩型で絞らない: 文字列はどの長さでも (写すだけ)
#[flux_rs::spec(fn(&[u16], &mut Buffer))]
pub(crate) fn remove_blanks(s: &[u16], buffer: &mut Buffer) {
    if s.is_empty() {
        return;
    }
    let lead = s.iter().take_while(|&&unit| unit == SPACE).count();
    let rest = s.get(lead..).unwrap_or_default();
    let mut moved = rest.to_vec();
    moved.push(NUL);
    buffer.put(0, &moved);
    let kept = rest.len().saturating_sub(rest.iter().rev().take_while(|&&unit| unit == SPACE).count());
    buffer.set(kept, NUL);
}

/// PathIsFileSpec。
///
/// # 契約
/// - 後: 字の頭に `\` も `:` も無ければ真 @test(sake::guests pathgridw::the_default_host_matches_windows) @test(sake::guests pathgrid::the_default_host_matches_windows) @kani(path_rules_never_panic)
///
/// 篩型で絞らない: 文字列はどの長さでも (歩くだけ)
#[flux_rs::spec(fn(Form, &[u16]) -> bool)]
pub(crate) fn is_file_spec(form: Form, s: &[u16]) -> bool {
    !heads(form.walk(), s).into_iter().any(|i| matches!(at(s, i), BACKSLASH | COLON))
}

/// `"` の外の初めの空白の位置 (無ければ `None`)。
///
/// # 契約
/// - 後: 字の頭を歩き、`"` で内と外を替え、外の初めの空白の位置 @test(sake win::shlwapi::path::rules::tests::the_rules_match_the_windows_grids) @kani(path_rules_never_panic)
///
/// 篩型で絞らない: 文字列はどの長さでも (歩くだけ)
#[flux_rs::spec(fn(Form, &[u16]) -> Option<usize>)]
fn first_bare_space(form: Form, s: &[u16]) -> Option<usize> {
    let mut quoted = false;
    for i in heads(form.walk(), s) {
        match at(s, i) {
            SPACE if !quoted => return Some(i),
            QUOTE => quoted = !quoted,
            _ => {}
        }
    }
    None
}

/// PathGetArgs: 引数の初めの位置 (無ければ終わり)。
///
/// # 契約
/// - 後: `"` の外の初めの空白の後ろの空白を全て越えた位置、無ければ文字列の長さ @test(sake::guests pathgridw::the_default_host_matches_windows) @test(sake::guests pathgrid::the_default_host_matches_windows) @kani(path_rules_never_panic)
///
/// 篩型で絞らない: 文字列はどの長さでも (歩くだけ)
#[flux_rs::spec(fn(Form, &[u16]) -> usize)]
pub(crate) fn get_args(form: Form, s: &[u16]) -> usize {
    let Some(space) = first_bare_space(form, s) else { return s.len() };
    let spaces = s.get(space..).unwrap_or_default().iter().take_while(|&&unit| unit == SPACE).count();
    space.saturating_add(spaces)
}

/// PathRemoveArgs: 引数とその前の空白を除く。
///
/// # 契約
/// - 後: `"` の外に空白が無ければ変えない。あれば初めの空白を 0 にし、引数 ([`get_args`]) があれば初めの空白から引数の前までを
///   全て 0 にする (引数が無ければ後ろの空白は残る、guest/pathgrid.h の `   `) @test(sake::guests pathgridw::the_default_host_matches_windows) @test(sake::guests pathgrid::the_default_host_matches_windows) @kani(path_rules_never_panic)
///
/// 篩型で絞らない: 文字列はどの長さでも (比べるだけ)
#[flux_rs::spec(fn(Form, &[u16], &mut Buffer))]
pub(crate) fn remove_args(form: Form, s: &[u16], buffer: &mut Buffer) {
    let Some(space) = first_bare_space(form, s) else { return };
    let args = get_args(form, s);
    let end = if args < s.len() { args } else { space.saturating_add(1) };
    let mut place = space;
    while place < end {
        buffer.set(place, NUL);
        place = place.saturating_add(1);
    }
}

/// PathIsUNCServer: `\\server` (後ろに `\` が無い)。
///
/// # 契約
/// - 後: `\\` で始まり、3 単位目が `?` でなく (`\\?` は偽、guest/pathgrid.h の `\\?`)、3 単位目から `\` が無ければ真 @test(sake::guests pathgridw::the_default_host_matches_windows) @test(sake::guests pathgrid::the_default_host_matches_windows) @kani(path_rules_never_panic)
///
/// 篩型で絞らない: 文字列はどの長さでも (歩くだけ)
#[flux_rs::spec(fn(Form, &[u16]) -> bool)]
pub(crate) fn is_unc_server(form: Form, s: &[u16]) -> bool {
    plain_unc(s) && !heads(form.walk(), s).into_iter().any(|i| i >= 2 && at(s, i) == BACKSLASH)
}

/// PathIsUNCServerShare: `\\server\share` (後ろに `\` がちょうど一つ)。
///
/// # 契約
/// - 後: `\\` (W は `\\?\UNC\`) の後ろに `\` がちょうど一つなら真。`\\?` の他の形は偽 @test(sake::guests pathgridw::the_default_host_matches_windows) @test(sake::guests pathgrid::the_default_host_matches_windows) @kani(path_rules_never_panic)
///
/// 篩型で絞らない: 文字列はどの長さでも (歩くだけ)
#[flux_rs::spec(fn(Form, &[u16]) -> bool)]
pub(crate) fn is_unc_server_share(form: Form, s: &[u16]) -> bool {
    let start = if prefixed_unc(form, s) {
        8
    } else if plain_unc(s) {
        2
    } else {
        return false;
    };
    heads(form.walk(), s).into_iter().filter(|&i| i >= start && at(s, i) == BACKSLASH).count() == 1
}

/// PathQuoteSpaces: 空白があれば `"` で囲む。囲めば真。
///
/// # 契約
/// - 後: 字の頭に空白があり、長さ + 3 が MAX_PATH より小さければ、`"`・文字列・`"`・0 を書いて真。他は偽で変えない @test(sake::guests pathgridw::the_default_host_matches_windows) @test(sake::guests pathgrid::the_default_host_matches_windows) @kani(path_rules_never_panic)
///
/// 篩型で絞らない: 文字列はどの長さでも (写すだけ)
#[flux_rs::spec(fn(Form, &[u16], &mut Buffer) -> bool)]
pub(crate) fn quote_spaces(form: Form, s: &[u16], buffer: &mut Buffer) -> bool {
    if !heads(form.walk(), s).into_iter().any(|i| at(s, i) == SPACE) || s.len().saturating_add(3) >= MAX_PATH {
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
/// - 後: 拡張子 ([`find_extension`]) があるか、長さと `ext` の長さの和が MAX_PATH 以上なら偽で変えない。他は終わりに `ext` と 0 を書いて真 @test(sake::guests pathgridw::the_default_host_matches_windows) @test(sake::guests pathgrid::the_default_host_matches_windows) @kani(path_rules_never_panic)
///
/// 篩型で絞らない: 文字列はどの長さでも (写すだけ)
#[flux_rs::spec(fn(Form, &[u16], &[u16], &mut Buffer) -> bool)]
pub(crate) fn add_extension(form: Form, s: &[u16], ext: &[u16], buffer: &mut Buffer) -> bool {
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
/// - 後: 拡張子の位置と `ext` の長さの和が MAX_PATH 以上なら偽で変えない。他は拡張子の位置から `ext` と 0 を書いて真 @test(sake::guests pathgridw::the_default_host_matches_windows) @test(sake::guests pathgrid::the_default_host_matches_windows) @kani(path_rules_never_panic)
///
/// 篩型で絞らない: 文字列はどの長さでも (写すだけ)
#[flux_rs::spec(fn(Form, &[u16], &[u16], &mut Buffer) -> bool)]
pub(crate) fn rename_extension(form: Form, s: &[u16], ext: &[u16], buffer: &mut Buffer) -> bool {
    let dot = find_extension(form, s);
    if dot.saturating_add(ext.len()) >= MAX_PATH {
        return false;
    }
    let mut tail = ext.to_vec();
    tail.push(NUL);
    buffer.put(dot, &tail);
    true
}

#[cfg(test)]
mod tests;
