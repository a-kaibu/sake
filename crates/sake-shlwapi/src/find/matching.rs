//! 読み取った文字の並びの中で語を探す。

use super::*;

/// 分けた字: 初めの位置 (族の単位の数) と、比べる UTF-16 の単位。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Piece {
    /// 初めの位置。
    pub(super) at: usize,
    /// 書いた字 ([`Letter::code`])。
    pub(super) code: u16,
    /// UTF-16 の単位。
    pub(super) unit: u16,
    /// 2 バイトの字の先頭のバイトだけの単位 (他の字は `unit`)。
    pub(super) head: u16,
    /// 2 バイトの字か。
    pub(super) pair: bool,
}

/// 表 `runs` の、単位 `unit` の仲間。
///
/// # 契約
/// - 拒む: 表に無い単位は `None`
/// - 後: 単位を含む続きの仲間 @test(sake win::shlwapi::find::tests::the_tables_hold_the_measured_classes)
pub(super) fn listed(runs: &[ClassRun], unit: u16) -> Option<u16> {
    let run = runs.get(runs.partition_point(|run| run.to < unit))?;
    let step = unit.checked_sub(run.from)?;
    Some(run.class.saturating_add(if run.rising { step } else { 0 }))
}

/// 並べ方の設定 `locale` の、単位 `unit` の仲間 (`first` が StrStr のものなら大小を区別する仲間)。
///
/// # 契約
/// - 後: 日本語の設定は guest/strfoldja.txt と strsameja.txt、英語の設定は guest/strfold0.golden から strfold7.golden と strsame.golden の表の値 (無ければ自分) @test(sake win::shlwapi::find::tests::the_tables_hold_the_measured_classes)
pub(super) fn class(locale: CodePage, first: First, unit: u16) -> u16 {
    let japanese = locale == CodePage::Japanese;
    let same = match first {
        First::Unit => listed(if japanese { &SAME_JAPANESE } else { &SAME_WESTERN }, unit),
        First::Class => None,
    };
    let own = if japanese { same.or_else(|| listed(&FOLDED_JAPANESE, unit)) } else { same };
    own.or_else(|| listed(&FOLDED_WESTERN, unit)).absent(Absent::NotFound, unit)
}

/// 並べ方の設定 `locale` の、単位 `unit` の働き。
///
/// # 契約
/// - 後: 日本語の設定は guest/strkindja.txt、英語の設定は guest/strkind.golden の表の働き (印は [`mark_group`] の組)、無ければ平ら @test(sake win::shlwapi::find::tests::the_tables_hold_the_measured_classes)
pub(super) fn weight(locale: CodePage, unit: u16) -> Weight {
    let kinds: &[KindRun] = match locale {
        CodePage::Japanese => &KINDS_JAPANESE,
        CodePage::Western => &KINDS_WESTERN,
    };
    let kind = kinds.get(kinds.partition_point(|run| run.to < unit)).filter(|run| run.from <= unit).map(|run| run.kind);
    match kind {
        None => Weight::Plain,
        Some(Kind::Ignored) => Weight::Ignored,
        Some(Kind::Loose) => Weight::Loose,
        Some(Kind::Mark) => mark_group(unit).map(Weight::Mark).absent(Absent::NotFound, Weight::Loose),
    }
}

/// 比べる字にする。
///
/// # 契約
/// - 後: 書いた字 `code` の、単位 `unit` の [`class`]・[`weight`] と、印の前にあるときの種類 [`before`] (日本語の設定だけが漢字を受け継ぐ。値は仲間に直す) @test(sake win::shlwapi::find::tests::marks_follow_the_measured_previous_letters)
pub(super) fn letter(locale: CodePage, first: First, code: u16, unit: u16) -> Letter {
    let before = match before(unit, locale == CodePage::Japanese) {
        Before::Base(written) => Before::Base(class(locale, first, written)),
        kind @ (Before::Kana | Before::Sign | Before::Unmeasured) => kind,
    };
    Letter { code, unit, class: class(locale, first, unit), weight: weight(locale, unit), before }
}

/// バイトの列を既定の ANSI コードページの字に分ける。
///
/// # 契約
/// - 拒む: 932 の先頭のバイトの後ろに 0x40 より小さいバイトがあれば (一つの字にならない列、測っていない) `None`
/// - 後: 932 は先頭のバイトと次のバイトで一つの字 (終わりの先頭のバイトは一つで)、他は一バイトずつ。単位は変換できない列を U+30FB に置き換える MultiByteToWideChar の答え @test(sake win::shlwapi::find::tests::the_rules_match_the_windows_grids)
pub(super) fn pieces_of_bytes(bytes: &[u8], code_page: CodePage) -> Option<Vec<Piece>> {
    let mut pieces = Vec::with_capacity(bytes.len());
    let mut at = 0usize;
    while let Some(&first) = bytes.get(at) {
        let next = at.saturating_add(1);
        let trail = match code_page {
            CodePage::Japanese if cp932::is_lead(first) => bytes.get(next).copied(),
            CodePage::Japanese | CodePage::Western => None,
        };
        let head = match code_page {
            CodePage::Western => western_unit(first),
            CodePage::Japanese => cp932::decode_one(first, &[], Invalid::Replace).ok()?.0,
        };
        let (code, unit, after) = match trail {
            None => (u16::from(first), head, next),
            Some(trail) if trail < 0x40 => return None,
            Some(trail) => (u16::from_be_bytes([first, trail]), cp932::decode_one(first, &[trail], Invalid::Replace).ok()?.0, next.saturating_add(1)),
        };
        pieces.push(Piece { at, code, unit, head, pair: trail.is_some() });
        at = after;
    }
    Some(pieces)
}

/// 単位の列を字に分ける。
///
/// # 契約
/// - 後: 一単位が一つの字 @test(sake win::shlwapi::find::tests::the_rules_match_the_windows_grids)
pub(super) fn pieces_of_units(units: &[u16]) -> Vec<Piece> {
    units.iter().enumerate().map(|(at, &unit)| Piece { at, code: unit, unit, head: unit, pair: false }).collect()
}

/// 探した答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Found {
    /// 見つかった位置 (族の単位の数)。
    At(usize),
    /// 無い。
    Missing,
    /// 答えが測っていない重みで決まる。
    Unmeasured,
}

/// 字の列を比べる字にする。
///
/// # 契約
/// - 後: 一字ずつの [`letter`] @test(sake win::shlwapi::find::tests::the_rules_match_the_windows_grids)
pub(super) fn letters(pieces: &[Piece], locale: CodePage, first: First) -> Vec<Letter> {
    pieces.iter().map(|piece| letter(locale, first, piece.code, piece.unit)).collect()
}

/// 字の列の長さ (族の単位の数)。
///
/// # 契約
/// - 後: 終わりの字の初めの位置と幅の和 (2 バイトの字は 2) @kani(find_window_lengths)
pub(super) fn units_of(pieces: &[Piece]) -> usize {
    pieces.last().map(|piece| piece.at.saturating_add(piece.width())).absent(Absent::Empty, 0)
}

/// `text` の `index` 番目の字からの列が `sought` と同じか。`sought` の長さ `len` (族の単位の数) で切った列を比べる。
///
/// A の StrStrI と StrRStrI は、探す側のバイトの数で切った列を比べるので、2 バイトの字の途中で切れることがある (932 の
/// `a%83a` の中の `a%83` は 0 で見つかる。guest/strgrid.ja-golden の sa33)。
///
/// # 契約
/// - 拒む: 答えが測っていない重みで決まるなら `None`
/// - 後: 初めの字が違えば偽。他は、切った列 (途中で切れた字は先頭のバイトだけの字) の [`begins`] @test(sake win::shlwapi::find::tests::the_rules_match_the_windows_grids)
pub(super) fn begins_at(text: &[Piece], index: usize, sought: &[Letter], len: usize, first: First, locale: CodePage) -> Option<bool> {
    let rest = text.get(index..).absent_default(Absent::PastEnd);
    let (Some(head), Some(wanted)) = (rest.first(), sought.first()) else { return Some(sought.is_empty()) };
    if !begun(letter(locale, first, head.code, head.unit), *wanted, first) {
        return Some(false);
    }
    let end = head.at.saturating_add(len);
    let mut window = Vec::with_capacity(sought.len());
    for piece in rest {
        let left = end.saturating_sub(piece.at);
        if left == 0 {
            break;
        }
        window.push(if left < piece.width() { letter(locale, first, piece.code >> 8, piece.head) } else { letter(locale, first, piece.code, piece.unit) });
    }
    begins(&window, sought, first)
}

/// `text` の中の、`wanted` と同じ初めの列の位置 (`first` の [`First::Class`] は StrStrI、[`First::Unit`] は StrStrW)。
///
/// # 契約
/// - 後: 空の `wanted` は、StrStrI なら初めの無視される字の位置 (無ければ無い)、StrStr なら無い。他は [`begins`] が真の最も前の位置で、それより前に決まらない所があれば `Unmeasured` @test(sake win::shlwapi::find::tests::the_rules_match_the_windows_grids)
pub(super) fn find_first(text: &[Piece], wanted: &[Piece], first: First, locale: CodePage) -> Found {
    if wanted.is_empty() && first == First::Unit {
        return Found::Missing;
    }
    let sought = letters(wanted, locale, first);
    let len = units_of(wanted);
    for (index, piece) in text.iter().enumerate() {
        let hit = if sought.is_empty() {
            Some(weight(locale, piece.unit) == Weight::Ignored)
        } else {
            begins_at(text, index, &sought, len, first, locale)
        };
        match hit {
            Some(true) => return Found::At(piece.at),
            Some(false) => {}
            None => return Found::Unmeasured,
        }
    }
    Found::Missing
}

/// `text` の中の、一字ずつ単独で比べて `wanted` と同じ初めの列の位置 (StrStrA) と、並べ方で字を比べたか。
///
/// # 契約
/// - 後: 空の `wanted` は無い。他は [`begins_alone`] が真の最も前の位置。そこまでに並べ方で比べた組があれば二つ目が真 @test(sake win::shlwapi::find::tests::the_rules_match_the_windows_grids) @test(sake::guests strfirstt_matches_japanese_windows)
pub(super) fn find_alone(text: &[Piece], wanted: &[Piece], locale: CodePage) -> (Found, bool) {
    if wanted.is_empty() {
        return (Found::Missing, false);
    }
    let letters_of_text = letters(text, locale, First::Unit);
    let sought = letters(wanted, locale, First::Unit);
    let mut sorted = false;
    for (index, piece) in text.iter().enumerate() {
        let answer = begins_alone(letters_of_text.get(index..).absent_default(Absent::PastEnd), &sought);
        sorted |= answer.sorted;
        if answer.same {
            return (Found::At(piece.at), sorted);
        }
    }
    (Found::Missing, sorted)
}

/// `text` の中の、位置 `last` (族の単位の数、`None` は終わり) より前から始まり、大小を区別せずに `wanted` と同じ最後の列の位置
/// (StrRStrI)。
///
/// # 契約
/// - 後: 空の `wanted` は無い。他は [`begins`] が真の最も後ろの位置で、それより後ろに決まらない所があれば `Unmeasured` @test(sake win::shlwapi::find::tests::the_rules_match_the_windows_grids)
pub(super) fn find_last(text: &[Piece], last: Option<usize>, wanted: &[Piece], locale: CodePage) -> Found {
    if wanted.is_empty() {
        return Found::Missing;
    }
    let sought = letters(wanted, locale, First::Class);
    let len = units_of(wanted);
    for (index, piece) in text.iter().enumerate().rev() {
        if last.is_some_and(|last| piece.at >= last) {
            continue;
        }
        match begins_at(text, index, &sought, len, First::Class, locale) {
            Some(true) => return Found::At(piece.at),
            Some(false) => {}
            None => return Found::Unmeasured,
        }
    }
    Found::Missing
}

/// 終わりの引数 `last` の、文字列の初め `text` からの位置 (族の単位の数)。
///
/// # 契約
/// - 拒む: 文字列の初めより前か、長さ `len` の終わりより後ろか、単位の途中のアドレス (測っていない) は `None`
/// - 後: 単位の数の位置 @kani(find_last_offsets)
pub(super) fn offset(text: u32, last: u32, len: usize, wide: bool) -> Option<usize> {
    let bytes = usize::try_from(last.checked_sub(text)?).ok()?;
    let units = if wide {
        if bytes & 1 != 0 {
            return None;
        }
        bytes >> 1
    } else {
        bytes
    };
    (units <= len).then_some(units)
}
