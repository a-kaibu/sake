//! shlwapi のパスの関数の規則。
//!
//! 規則は Windows 実機の格子 (guest/pathgrid.h: 6 字 × 長さ 0〜4 の全ての文字列と手で選んだ文字列を 24 種の関数に通した
//! 出力、guest/pathgrid.golden・pathgridw.golden・pathgrid.ja-golden) から決めた。A の関数は `\\?\` の接頭辞を知らない
//! (W だけが `\\?\C:`・`\\?\UNC\` を根として扱う)。どの関数も、終わりの 0 を含めたバッファ ([`Buffer`]) を書き換える。
//!
//! 文字は単位 (A はバイト、W は UTF-16 の単位) の列で、A の 932 では先頭のバイトと次のバイトを一つの字として歩く
//! ([`Walk`])。区切りの `\` (0x5C) は 2 バイトの字の 2 バイト目にも現れるので、字の頭だけを区切りとして見る。

mod join;
mod root;
pub use self::join::{Part, append, appended, bare_root, below, canonicalize, combine, joined, part_end, part_of, step_back};
use sake_num::{Absent, OrAbsent};
use self::root::{VOLUME_END, after_root, drive_at, plain_unc, prefixed_disk, prefixed_unc, prefixed_volume, question, root_drive_at, root_only, starts};

/// `\`。
pub const BACKSLASH: u16 = 0x5C;
/// `/`。
const SLASH: u16 = 0x2F;
/// `:`。
pub const COLON: u16 = 0x3A;
/// `.`。
const DOT: u16 = 0x2E;
/// 空白。
pub const SPACE: u16 = 0x20;
/// `"`。
const QUOTE: u16 = 0x22;
/// `?`。
const QUESTION: u16 = 0x3F;
/// 終わりの 0。
const NUL: u16 = 0;
/// MAX_PATH (終わりの 0 を含む単位の数の上限)。
pub const MAX_PATH: usize = 260;

/// 文字列の形 (どの関数の族か)。
#[derive(Clone, Copy, Debug)]
pub enum Form {
    /// W の関数 (UTF-16 の単位、`\\?\` の接頭辞を根として扱う)。
    Wide,
    /// A の関数 (バイト、既定の ANSI コードページで字を歩く。`\\?\` は知らない)。
    Ansi(Walk),
}

/// 字の歩き方 (A のコードページによる)。
#[derive(Clone, Copy, Debug)]
pub enum Walk {
    /// どの単位も一つの字。
    Single,
    /// 述語が先頭とするバイトは、次の単位が終わりの 0 でなければ 2 単位の字 (932)。
    Paired(fn(u8) -> bool),
}

impl Form {
    /// 字の歩き方。
    ///
    /// # 契約
    /// - 後: A の形の歩き方。W はどの単位も一つの字 @test(sake::guests pathgrid_matches_japanese_windows)
    ///
    /// 篩型で絞らない: 列挙子を写すだけ
    const fn walk(self) -> Walk {
        match self {
            Form::Ansi(walk) => walk,
            Form::Wide => Walk::Single,
        }
    }

    /// `\\?\` の接頭辞を根として扱うか (W だけ)。
    ///
    /// # 契約
    /// - 後: W なら真 @test(sake::guests pathgridw::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 列挙子を写すだけ
    const fn prefixes(self) -> bool {
        matches!(self, Form::Wide)
    }
}

/// 関数が書き換えるバッファ: 文字列と終わりの 0 (関数はその先へも書く)。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Buffer {
    /// 今の中身 (初めは文字列と終わりの 0)。
    units: Vec<u16>,
}

impl Buffer {
    /// 文字列 `text` (終わりの 0 を含めない) のバッファ。
    ///
    /// # 契約
    /// - 後: 中身は `text` と終わりの 0 @test(sake win::shlwapi::path::tests::the_rules_match_the_windows_grids)
    ///
    /// 篩型で絞らない: 文字列はどの長さでも (写すだけ)
    #[must_use]
    pub fn new(text: &[u16]) -> Self {
        let mut units = Vec::with_capacity(text.len().saturating_add(1));
        units.extend_from_slice(text);
        units.push(NUL);
        Buffer { units }
    }

    /// まだ何も書いていないバッファ (出力の先の今の中身を問わない関数の出力)。
    ///
    /// # 契約
    /// - 後: 中身は空 @test(sake::guests pathjoin::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 引数は無い
    #[must_use]
    pub const fn blank() -> Self {
        Buffer { units: Vec::new() }
    }

    /// 今の中身 (書いた所まで)。
    ///
    /// # 契約
    /// - 後: 初めの文字列と終わりの 0 の長さ以上の単位の列 @test(sake win::shlwapi::path::tests::the_rules_match_the_windows_grids)
    ///
    /// 篩型で絞らない: 借りるだけ
    #[must_use]
    pub fn units(&self) -> &[u16] {
        &self.units
    }

    /// 位置 `at` の単位を `unit` にする (今の長さより先なら、間を変えずに伸ばす位置は無いので、続く位置だけを許す)。
    ///
    /// # 契約
/// - 変える: self
    /// - 前: `at` は今の長さ以下 @caller
    /// - 後: `at` の単位は `unit` (今の長さなら一つ伸びる) @test(sake win::shlwapi::path::tests::the_rules_match_the_windows_grids)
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
/// - 変える: self
    /// - 前: `at` は今の長さ以下 @caller
    /// - 後: `at` から `units` が並ぶ @test(sake win::shlwapi::path::tests::the_rules_match_the_windows_grids)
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
/// - 後: `i` が長さより小さければその単位、他は 0 @kani(path_remove_file_spec_never_panics)
///
/// 篩型で絞らない: 位置はどの値でも (外は 0)
fn at(s: &[u16], i: usize) -> u16 {
    s.get(i).copied().absent(Absent::PastEnd, NUL)
}

/// 位置 `t` で切る: `t` を 0 にし、前の字が `\` でその前までが根だけでなければ、それも 0 にする
/// (UNC の根の終わりで切ると 0 が二つ並ぶ、guest/pathgrid.h の `\\server\share\dir\file` の str)。
///
/// # 契約
/// - 変える: buffer
/// - 前: `t` は文字列の長さ以下 @caller
/// - 後: `t` は 0。前の字の頭が `\` で `..t` が根だけでなければそれも 0 @test(sake::guests pathgridw::the_default_host_matches_windows)
///
/// 篩型で絞らない: 位置は呼ぶ側が文字列の中に限る
#[flux_rs::spec(fn(Form, &[u16], &mut Buffer, usize))]
fn cut_trimmed(form: Form, s: &[u16], buffer: &mut Buffer, t: usize) {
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
///
/// 篩型で絞らない: 位置はどの値でも (比べるだけ)
fn head_before(walk: Walk, s: &[u16], limit: usize) -> Option<usize> {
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
///
/// 篩型で絞らない: 位置はどの値でも (足すだけ)
fn step(walk: Walk, s: &[u16], place: usize) -> usize {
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
///
/// 篩型で絞らない: 位置はどの値でも (歩くだけ)
fn find_head(walk: Walk, s: &[u16], from: usize, unit: u16) -> Option<usize> {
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
///
/// 篩型で絞らない: 位置はどの値でも (歩くだけ)
fn heads_of(walk: Walk, s: &[u16], from: usize, to: usize, unit: u16) -> (Option<usize>, usize) {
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

/// PathRemoveFileSpec: 最後の部分を消す。消せば真。
///
/// # 契約
/// - 変える: buffer
/// - 後: 空なら偽で変えない。根 (W は `\\?\X:` も) の後ろの最後の `\` で切る (前の字も `\` ならそれも 0、それが UNC の根の
///   最後の `\` なら次の単位も 0)。`\` が無ければ根の後ろを 0 にし、根だけなら偽 @test(sake::guests pathgridw::the_default_host_matches_windows) @test(sake::guests pathgrid::the_default_host_matches_windows) @kani(path_remove_file_spec_never_panics)
///
/// 篩型で絞らない: 文字列はどの長さでも (歩くだけ)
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
///
/// 篩型で絞らない: 文字列はどの長さでも (比べるだけ)
fn file_spec_root(form: Form, s: &[u16]) -> usize {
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

/// 区切り (`\` と `/`) か。
///
/// # 契約
/// - 後: `\` か `/` なら真 @kani(path_find_file_name_never_panics)
///
/// 篩型で絞らない: 単位はどの値でも (比べるだけ)
const fn separator(unit: u16) -> bool {
    unit == BACKSLASH || unit == SLASH
}

/// PathFindFileName: ファイルの名前の初めの位置。
///
/// # 契約
/// - 後: 区切り (`\`・`/`、と区切りで分けた部分に一つだけある `:`) のうち、次の字が区切りでも終わりでもない最後のものの次の
///   位置。無ければ 0 @test(sake::guests pathgridw::the_default_host_matches_windows) @test(sake::guests pathgrid::the_default_host_matches_windows) @kani(path_find_file_name_never_panics)
///
/// 篩型で絞らない: 文字列はどの長さでも (歩くだけ)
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
///
/// 篩型で絞らない: 文字列はどの長さでも (歩くだけ)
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
///
/// 篩型で絞らない: 文字列はどの長さでも (歩くだけ)
fn last_head(form: Form, s: &[u16]) -> usize {
    head_before(form.walk(), s, s.len()).absent(Absent::Empty, 0)
}

/// PathIsRoot。
///
/// # 契約
/// - 後: [`root_only`]。A は `\\?` で始まれば偽 @test(sake::guests pathgridw::the_default_host_matches_windows) @test(sake::guests pathgrid::the_default_host_matches_windows) @kani(path_is_root_never_panics)
///
/// 篩型で絞らない: 文字列はどの長さでも (比べるだけ)
#[must_use]
pub fn is_root(form: Form, s: &[u16]) -> bool {
    !(matches!(form, Form::Ansi(_)) && question(s)) && root_only(form, s)
}

/// PathRemoveBackslash: 最後の字が `\` で根だけでなければ 0 にする。最後の字の位置を返す。
///
/// # 契約
/// - 変える: buffer
/// - 後: 最後の字の頭 (空なら 0) を返し、それが `\` で [`is_root`] が偽なら 0 にする @test(sake::guests pathgridw::the_default_host_matches_windows) @test(sake::guests pathgrid::the_default_host_matches_windows) @kani(path_remove_backslash_never_panics)
///
/// 篩型で絞らない: 文字列はどの長さでも (比べるだけ)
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
/// - 変える: buffer
/// - 後: 長さ + 1 が MAX_PATH 以上 (259 単位以上、guest/pathgrid.h の `#259`) なら `None` で変えない。空なら 0。最後の字が `\` でなければ終わりに `\` と 0 を書いて
///   長さ + 1、他は長さ @test(sake::guests pathgridw::the_default_host_matches_windows) @test(sake::guests pathgrid::the_default_host_matches_windows) @kani(path_add_backslash_never_panics)
///
/// 篩型で絞らない: 文字列はどの長さでも (比べるだけ)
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
/// - 変える: buffer
/// - 後: ファイルの名前が先頭でなければ、名前と終わりの 0 を先頭へ写す (後ろの単位はそのまま) @test(sake::guests pathgridw::the_default_host_matches_windows) @test(sake::guests pathgrid::the_default_host_matches_windows) @kani(path_strip_path_never_panics)
///
/// 篩型で絞らない: 文字列はどの長さでも (写すだけ)
#[flux_rs::spec(fn(Form, &[u16], &mut Buffer))]
pub fn strip_path(form: Form, s: &[u16], buffer: &mut Buffer) {
    let name = find_file_name(form, s);
    if name != 0 {
        let mut moved = s.get(name..).absent_default(Absent::PastEnd).to_vec();
        moved.push(NUL);
        buffer.put(0, &moved);
    }
}

/// PathIsRelative。
///
/// # 契約
/// - 後: 空なら真。`\` か `X:` (X は ASCII の英字) で始まれば偽、他は真 @test(sake::guests pathgridw::the_default_host_matches_windows) @test(sake::guests pathgrid::the_default_host_matches_windows) @kani(path_is_relative_never_panics)
///
/// 篩型で絞らない: 文字列はどの長さでも (比べるだけ)
#[must_use]
pub fn is_relative(s: &[u16]) -> bool {
    !(at(s, 0) == BACKSLASH || drive_at(s, 0))
}

/// PathIsUNC。
///
/// # 契約
/// - 後: `\\` で始まり、3 単位目が `?` でない (W は `\\?\UNC\` も) なら真 @test(sake::guests pathgridw::the_default_host_matches_windows) @test(sake::guests pathgrid::the_default_host_matches_windows) @kani(path_is_unc_never_panics)
///
/// 篩型で絞らない: 文字列はどの長さでも (比べるだけ)
#[must_use]
pub fn is_unc(form: Form, s: &[u16]) -> bool {
    plain_unc(s) || prefixed_unc(form, s)
}

/// PathStripToRoot: 根だけを残す。根があれば真。
///
/// # 契約
/// - 変える: buffer
/// - 後: 空なら偽で変えない。根が無ければ (A は `\\?` で始まるときも) 先頭を 0 にして偽。他は根の後ろで [`cut_trimmed`] して真 @test(sake::guests pathgridw::the_default_host_matches_windows) @test(sake::guests pathgrid::the_default_host_matches_windows) @kani(path_strip_to_root_never_panics)
///
/// 篩型で絞らない: 文字列はどの長さでも (比べるだけ)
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

/// PathSkipRoot: 根の後ろの位置 (無ければ `None`)。
///
/// # 契約
/// - 拒む: 根が無い、`\` の続かない `X:`、A の `\\?` は `None`
/// - 後: `X:` に `\` が続かなければ `None`、A の `\\?` は `None`、他は [`after_root`] @test(sake::guests pathgridw::the_default_host_matches_windows) @test(sake::guests pathgrid::the_default_host_matches_windows) @kani(path_skip_root_never_panics)
///
/// 篩型で絞らない: 文字列はどの長さでも (比べるだけ)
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
///
/// 篩型で絞らない: 文字列はどの長さでも (歩くだけ)
#[must_use]
pub fn find_next_component(form: Form, s: &[u16]) -> Option<usize> {
    if s.is_empty() {
        return None;
    }
    let Some(slash) = find_head(form.walk(), s, 0, BACKSLASH) else { return Some(s.len()) };
    let after = slash.saturating_add(1);
    Some(if at(s, after) == BACKSLASH { after.saturating_add(1) } else { after })
}

/// PathGetDriveNumber: `X:` の X の番号 (A=0)、無ければ -1。W は `\\?\` を飛ばす。
///
/// # 契約
/// - 後: (W は `\\?\` の後ろの) 先頭が ASCII の英字と `:` なら 0 から 25、他は -1 @test(sake::guests pathgridw::the_default_host_matches_windows) @test(sake::guests pathgrid::the_default_host_matches_windows) @kani(path_get_drive_number_never_panics)
///
/// 篩型で絞らない: 文字列はどの長さでも (比べるだけ)
#[must_use]
pub fn drive_number(form: Form, s: &[u16]) -> i32 {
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
/// - 変える: buffer
/// - 後: [`find_extension`] が終わりでなければ、その位置を 0 にする @test(sake::guests pathgridw::the_default_host_matches_windows) @test(sake::guests pathgrid::the_default_host_matches_windows) @kani(path_remove_extension_never_panics)
///
/// 篩型で絞らない: 文字列はどの長さでも (歩くだけ)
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
/// - 変える: buffer
/// - 後: 先頭と最後の単位が `"` (一つの `"` だけでもよい) なら、間を先頭へ写して 0 を書き、元の最後の位置も 0 にして真。他は偽で変えない @test(sake::guests pathgridw::the_default_host_matches_windows) @test(sake::guests pathgrid::the_default_host_matches_windows) @kani(path_unquote_spaces_never_panics)
///
/// 篩型で絞らない: 文字列はどの長さでも (写すだけ)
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
/// - 変える: buffer
/// - 後: 空なら変えない。先頭の空白を飛ばした残りを先頭へ写して 0 を書き、残りの最後の空白の並びの初めも 0 にする @test(sake::guests pathgridw::the_default_host_matches_windows) @test(sake::guests pathgrid::the_default_host_matches_windows) @kani(path_remove_blanks_never_panics)
///
/// 篩型で絞らない: 文字列はどの長さでも (写すだけ)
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

/// 位置 `i` から続く空白の数。
///
/// # 契約
/// - 後: `i` から空白でない単位か終わりまでの単位の数 @kani(path_remove_blanks_never_panics)
///
/// 篩型で絞らない: 位置はどの値でも (終わりで止まる)
fn spaces_from(s: &[u16], i: usize) -> usize {
    let mut place = i;
    while place < s.len() && at(s, place) == SPACE {
        place = place.saturating_add(1);
    }
    place.saturating_sub(i)
}

/// PathIsFileSpec。
///
/// # 契約
/// - 後: 字の頭に `\` も `:` も無ければ真 @test(sake::guests pathgridw::the_default_host_matches_windows) @test(sake::guests pathgrid::the_default_host_matches_windows) @kani(path_is_file_spec_never_panics)
///
/// 篩型で絞らない: 文字列はどの長さでも (歩くだけ)
#[must_use]
pub fn is_file_spec(form: Form, s: &[u16]) -> bool {
    find_head(form.walk(), s, 0, BACKSLASH).is_none() && find_head(form.walk(), s, 0, COLON).is_none()
}

/// `"` の外の初めの空白の位置 (無ければ `None`)。
///
/// # 契約
/// - 拒む: `"` の外に空白が無ければ `None`
/// - 後: 字の頭を歩き、`"` で内と外を替え、外の初めの空白の位置 @test(sake win::shlwapi::path::tests::the_rules_match_the_windows_grids) @kani(path_get_args_never_panics)
///
/// 篩型で絞らない: 文字列はどの長さでも (歩くだけ)
fn first_bare_space(form: Form, s: &[u16]) -> Option<usize> {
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

/// PathGetArgs: 引数の初めの位置 (無ければ終わり)。
///
/// # 契約
/// - 後: `"` の外の初めの空白の後ろの空白を全て越えた位置、無ければ文字列の長さ @test(sake::guests pathgridw::the_default_host_matches_windows) @test(sake::guests pathgrid::the_default_host_matches_windows) @kani(path_get_args_never_panics)
///
/// 篩型で絞らない: 文字列はどの長さでも (歩くだけ)
#[must_use]
pub fn get_args(form: Form, s: &[u16]) -> usize {
    let Some(space) = first_bare_space(form, s) else { return s.len() };
    space.saturating_add(spaces_from(s, space))
}

/// PathRemoveArgs: 引数とその前の空白を除く。
///
/// # 契約
/// - 変える: buffer
/// - 後: `"` の外に空白が無ければ変えない。あれば初めの空白を 0 にし、引数 ([`get_args`]) があれば初めの空白から引数の前までを
///   全て 0 にする (引数が無ければ後ろの空白は残る、guest/pathgrid.h の `   `) @test(sake::guests pathgridw::the_default_host_matches_windows) @test(sake::guests pathgrid::the_default_host_matches_windows) @kani(path_remove_args_never_panics)
///
/// 篩型で絞らない: 文字列はどの長さでも (比べるだけ)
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

/// PathIsUNCServer: `\\server` (後ろに `\` が無い)。
///
/// # 契約
/// - 後: `\\` で始まり 3 単位目が `?` でなく (`\\?` は偽、guest/pathgrid.h の `\\?`) 3 単位目から、または W の `\\?\UNC\` の後ろに `\` が無ければ真 @test(sake::guests pathgridw::the_default_host_matches_windows) @test(sake::guests pathgrid::the_default_host_matches_windows) @kani(path_is_unc_server_never_panics)
///
/// 篩型で絞らない: 文字列はどの長さでも (歩くだけ)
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
///
/// 篩型で絞らない: 文字列はどの長さでも (歩くだけ)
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

/// PathQuoteSpaces: 空白があれば `"` で囲む。囲めば真。
///
/// # 契約
/// - 変える: buffer
/// - 後: 字の頭に空白があり、長さ + 3 が MAX_PATH より小さければ、`"`・文字列・`"`・0 を書いて真。他は偽で変えない @test(sake::guests pathgridw::the_default_host_matches_windows) @test(sake::guests pathgrid::the_default_host_matches_windows) @kani(path_quote_spaces_never_panics)
///
/// 篩型で絞らない: 文字列はどの長さでも (写すだけ)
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
/// - 変える: buffer
/// - 後: 拡張子 ([`find_extension`]) があるか、長さと `ext` の長さの和が MAX_PATH 以上なら偽で変えない。他は終わりに `ext` と 0 を書いて真 @test(sake::guests pathgridw::the_default_host_matches_windows) @test(sake::guests pathgrid::the_default_host_matches_windows) @kani(path_add_extension_never_panics)
///
/// 篩型で絞らない: 文字列はどの長さでも (写すだけ)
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
/// - 変える: buffer
/// - 後: 拡張子の位置と `ext` の長さの和が MAX_PATH 以上なら偽で変えない。他は拡張子の位置から `ext` と 0 を書いて真 @test(sake::guests pathgridw::the_default_host_matches_windows) @test(sake::guests pathgrid::the_default_host_matches_windows) @kani(path_rename_extension_never_panics)
///
/// 篩型で絞らない: 文字列はどの長さでも (写すだけ)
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

/// 関数の働き。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Op {
    /// PathRemoveFileSpec。
    RemoveFileSpec,
    /// PathFindFileName。
    FindFileName,
    /// PathFindExtension。
    FindExtension,
    /// PathRemoveBackslash。
    RemoveBackslash,
    /// PathAddBackslash。
    AddBackslash,
    /// PathStripPath。
    StripPath,
    /// PathIsRelative。
    IsRelative,
    /// PathIsUNC。
    IsUnc,
    /// PathIsNetworkPath。ネットワークドライブの無い機械では、A も W の形で見た PathIsUNC と同じ。
    IsNetworkPath,
    /// PathIsRoot。
    IsRoot,
    /// PathStripToRoot。
    StripToRoot,
    /// PathSkipRoot。
    SkipRoot,
    /// PathFindNextComponent。
    FindNextComponent,
    /// PathGetDriveNumber。
    GetDriveNumber,
    /// PathRemoveExtension。
    RemoveExtension,
    /// PathUnquoteSpaces。
    UnquoteSpaces,
    /// PathRemoveBlanks。
    RemoveBlanks,
    /// PathIsFileSpec。
    IsFileSpec,
    /// PathRemoveArgs。
    RemoveArgs,
    /// PathGetArgs。
    GetArgs,
    /// PathIsUNCServer。
    IsUncServer,
    /// PathIsUNCServerShare。
    IsUncServerShare,
    /// PathQuoteSpaces。
    QuoteSpaces,
    /// PathAddExtension。
    AddExtension,
    /// PathRenameExtension。
    RenameExtension,
}

impl Op {
    /// 全ての働き (並びは列挙子の順)。
    pub const ALL: [Op; 25] = [
        Op::RemoveFileSpec,
        Op::FindFileName,
        Op::FindExtension,
        Op::RemoveBackslash,
        Op::AddBackslash,
        Op::StripPath,
        Op::IsRelative,
        Op::IsUnc,
        Op::IsNetworkPath,
        Op::IsRoot,
        Op::StripToRoot,
        Op::SkipRoot,
        Op::FindNextComponent,
        Op::GetDriveNumber,
        Op::RemoveExtension,
        Op::UnquoteSpaces,
        Op::RemoveBlanks,
        Op::IsFileSpec,
        Op::RemoveArgs,
        Op::GetArgs,
        Op::IsUncServer,
        Op::IsUncServerShare,
        Op::QuoteSpaces,
        Op::AddExtension,
        Op::RenameExtension,
    ];
}

/// 規則の答え (返り値の形)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answer {
    /// 真偽。
    Flag(bool),
    /// 文字列の初めからの単位の数の位置 (`None` は NULL)。
    Place(Option<usize>),
    /// 整数 (PathGetDriveNumber)。
    Number(i32),
    /// 返り値の無い関数。
    Nothing,
}

/// PathAddExtension の NULL の拡張子 (`.exe`、guest/pathgrid.h の ae)。
pub const DOT_EXE: [u16; 4] = [0x2E, 0x65, 0x78, 0x65];

/// 働き `op` を文字列 `text` (終わりの 0 を含めない) に施す。
///
/// # 契約
/// - 変える: buffer
/// - 後: [`rules`] の該当する関数の答えと、書き換えたバッファ @test(sake win::shlwapi::path::tests::the_rules_match_the_windows_grids) @kani(path_remove_file_spec_never_panics) @kani(path_add_extension_never_panics)
///
/// 篩型で絞らない: 文字列はどの長さでも (規則に渡すだけ)
#[must_use]
pub fn apply(form: Form, op: Op, text: &[u16], ext: &[u16], buffer: &mut Buffer) -> Answer {
    match op {
        Op::RemoveFileSpec => Answer::Flag(remove_file_spec(form, text, buffer)),
        Op::FindFileName => Answer::Place(Some(find_file_name(form, text))),
        Op::FindExtension => Answer::Place(Some(find_extension(form, text))),
        Op::RemoveBackslash => Answer::Place(Some(remove_backslash(form, text, buffer))),
        Op::AddBackslash => Answer::Place(add_backslash(form, text, buffer)),
        Op::StripPath => {
            strip_path(form, text, buffer);
            Answer::Nothing
        }
        Op::IsRelative => Answer::Flag(is_relative(text)),
        Op::IsUnc => Answer::Flag(is_unc(form, text)),
        Op::IsNetworkPath => Answer::Flag(is_unc(Form::Wide, text)),
        Op::IsRoot => Answer::Flag(is_root(form, text)),
        Op::StripToRoot => Answer::Flag(strip_to_root(form, text, buffer)),
        Op::SkipRoot => Answer::Place(skip_root(form, text)),
        Op::FindNextComponent => Answer::Place(find_next_component(form, text)),
        Op::GetDriveNumber => Answer::Number(drive_number(form, text)),
        Op::RemoveExtension => {
            remove_extension(form, text, buffer);
            Answer::Nothing
        }
        Op::UnquoteSpaces => Answer::Flag(unquote_spaces(text, buffer)),
        Op::RemoveBlanks => {
            remove_blanks(text, buffer);
            Answer::Nothing
        }
        Op::IsFileSpec => Answer::Flag(is_file_spec(form, text)),
        Op::RemoveArgs => {
            remove_args(form, text, buffer);
            Answer::Nothing
        }
        Op::GetArgs => Answer::Place(Some(get_args(form, text))),
        Op::IsUncServer => Answer::Flag(is_unc_server(form, text)),
        Op::IsUncServerShare => Answer::Flag(is_unc_server_share(form, text)),
        Op::QuoteSpaces => Answer::Flag(quote_spaces(form, text, buffer)),
        Op::AddExtension => Answer::Flag(add_extension(form, text, ext, buffer)),
        Op::RenameExtension => Answer::Flag(rename_extension(form, text, ext, buffer)),
    }
}

/// A の働き `op` が文字列 `text` の字を歩くか (user32 がまだ読み込まれていなければ、ここで読み込まれて最後のエラーが ERROR_SXS_KEY_NOT_FOUND になる)。
///
/// 日本語版の Windows 実機 (guest/pathwarm.golden: 27 個の関数と 25 個の文字列の組ごとに、新しいプロセスで一度呼んだ) で測った決まり:
/// 空の文字列では歩かない。根を調べる四つは `\\名前` のときだけ、PathStripToRoot は根があるときだけ、PathFindNextComponent は初めが
/// `\` でないとき、PathIsFileSpec は初めが `\` でも `:` でもないとき、PathQuoteSpaces は初めが空白でないときに歩く。PathIsRelative・
/// PathIsUNC・PathGetDriveNumber・PathUnquoteSpaces は歩かない。
///
/// # 契約
/// - 後: 上の決まりで字を歩くなら真 @test(sake::guests pathwarm_matches_japanese_windows) @kani(path_first_call)
///
/// 篩型で絞らない: 文字列はどの長さでも (先頭を見るだけ)
#[must_use]
pub fn walks(form: Form, op: Op, text: &[u16]) -> bool {
    let Some(&head) = text.first() else { return false };
    match op {
        Op::IsRelative | Op::IsUnc | Op::IsNetworkPath | Op::GetDriveNumber | Op::UnquoteSpaces => false,
        Op::IsRoot | Op::SkipRoot | Op::IsUncServer | Op::IsUncServerShare => text.len() > 2 && is_unc(form, text),
        Op::StripToRoot => strip_to_root(form, text, &mut Buffer::new(text)),
        Op::FindNextComponent => head != BACKSLASH,
        Op::IsFileSpec => head != BACKSLASH && head != COLON,
        Op::QuoteSpaces => head != SPACE,
        Op::RemoveFileSpec
        | Op::FindFileName
        | Op::FindExtension
        | Op::RemoveBackslash
        | Op::AddBackslash
        | Op::StripPath
        | Op::RemoveExtension
        | Op::RemoveBlanks
        | Op::RemoveArgs
        | Op::GetArgs
        | Op::AddExtension
        | Op::RenameExtension => true,
    }
}

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;
