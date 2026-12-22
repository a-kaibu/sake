//! shlwapi の部分文字列を探す関数 (StrStr・StrStrI・StrRStrI の A と W)。
//!
//! 規則は [`rules`] (純な関数) にあり、Windows 実機の格子 (guest/strgrid.h: 英語版の CI と日本語版の 808) と全ての行で
//! 照らす。ここはゲストの文字列を読み、字に分け、見つかった場所のアドレスを返す。
//!
//! 測った決まり (guest/strgrid.golden・strgridw.golden・strgrid.ja-golden):
//! - NULL の引数の答えは NULL。最後のエラーは変えない。
//! - StrStr は、初めの字は単位のまま、続く字は大小を区別する並べ方で比べる (W は列で、A は一字ずつ単独で)。空の探す側は NULL。A の 932 はどの関数も先頭の
//!   バイトと次のバイトを一つの字として歩き、2 バイト目からは見つけない。
//! - StrStrI は並べ方で同じとみなす字を区別しない。空の探す側は、無視される字 (U+00AD など) の初めの所を返し、無ければ NULL。
//! - StrRStrI は、終わりの位置より前から始まる最後のものを返す (見つかった列は終わりの位置を越えてよい)。空の探す側は NULL。
//! - 最後のエラーは、プロセスで初めての準備 ([`prepared`]) をした呼び出しだけが変える (guest/strfirst.h)。

pub(super) mod rules;
#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

use crate::end::End;
use crate::run::CodePage;
use crate::win::Reply;
use crate::win::api::{Api, api, unsupported};
use crate::win::cases::ShlwapiCase;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::kernel32::codepage::cp932::{self, Invalid};
use crate::win::kernel32::codepage::{Length, read_bytes, read_units, western_unit};

use self::rules::{Before, First, Letter, Weight, before, begins, begins_alone, begun, mark_group};
use super::{Shlwapi, needs};

/// 部分文字列を探す関数。
pub static APIS: [Api; 6] = [
    api!(Shlwapi, "StrRStrIA", str_rstr_i_a),
    api!(Shlwapi, "StrRStrIW", str_rstr_i_w),
    api!(Shlwapi, "StrStrA", str_str_a),
    api!(Shlwapi, "StrStrIA", str_str_i_a),
    api!(Shlwapi, "StrStrIW", str_str_i_w),
    api!(Shlwapi, "StrStrW", str_str_w),
];

/// 字の働きの表の値。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    /// 重みが無い。
    Ignored,
    /// 前の字に結合するか、二つ以上の重みに広がる。
    Loose,
    /// 前の字で変わる長音と繰り返しの印 (組は [`mark_group`])。
    Mark,
}

/// 同じとみなす仲間の続き: `from` から `to` の単位の仲間は `class` (`rising` なら 1 ずつ増える)。
struct ClassRun {
    /// 初めの単位。
    from: u16,
    /// 終わりの単位。
    to: u16,
    /// 初めの単位の仲間。
    class: u16,
    /// 単位と共に増えるか。
    rising: bool,
}

/// 働きの続き: `from` から `to` の単位。
struct KindRun {
    /// 初めの単位。
    from: u16,
    /// 終わりの単位。
    to: u16,
    /// 働き。
    kind: Kind,
}

include!(concat!(env!("OUT_DIR"), "/fold_table.rs"));

/// 文字列の族。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Family {
    /// A の関数 (既定の ANSI コードページのバイト)。
    Ansi,
    /// W の関数 (UTF-16 の単位)。
    Wide,
}

/// 分けた字: 初めの位置 (族の単位の数) と、比べる UTF-16 の単位。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Piece {
    /// 初めの位置。
    at: usize,
    /// 書いた字 ([`Letter::code`])。
    code: u16,
    /// UTF-16 の単位。
    unit: u16,
    /// 2 バイトの字の先頭のバイトだけの単位 (他の字は `unit`)。
    head: u16,
    /// 2 バイトの字か。
    pair: bool,
}

/// 表 `runs` の、単位 `unit` の仲間。
///
/// # 契約
/// - 拒む: 表に無い単位は `None`
/// - 後: 単位を含む続きの仲間 @test(sake win::shlwapi::find::tests::the_tables_hold_the_measured_classes)
///
/// 篩型で絞らない: 単位はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&[ClassRun], u16) -> Option<u16>)]
fn listed(runs: &[ClassRun], unit: u16) -> Option<u16> {
    let run = runs.get(runs.partition_point(|run| run.to < unit))?;
    let step = unit.checked_sub(run.from)?;
    Some(run.class.saturating_add(if run.rising { step } else { 0 }))
}

/// 並べ方の設定 `locale` の、単位 `unit` の仲間 (`first` が StrStr のものなら大小を区別する仲間)。
///
/// # 契約
/// - 後: 日本語の設定は guest/strfoldja.txt と strsameja.txt、英語の設定は guest/strfold0.golden から strfold7.golden と strsame.golden の表の値 (無ければ自分) @test(sake win::shlwapi::find::tests::the_tables_hold_the_measured_classes)
///
/// 篩型で絞らない: 単位はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(CodePage, First, u16) -> u16)]
fn class(locale: CodePage, first: First, unit: u16) -> u16 {
    let japanese = locale == CodePage::Japanese;
    let same = match first {
        First::Unit => listed(if japanese { &SAME_JAPANESE } else { &SAME_WESTERN }, unit),
        First::Class => None,
    };
    let own = if japanese { same.or_else(|| listed(&FOLDED_JAPANESE, unit)) } else { same };
    own.or_else(|| listed(&FOLDED_WESTERN, unit)).unwrap_or(unit)
}

/// 並べ方の設定 `locale` の、単位 `unit` の働き。
///
/// # 契約
/// - 後: 日本語の設定は guest/strkindja.txt、英語の設定は guest/strkind.golden の表の働き (印は [`mark_group`] の組)、無ければ平ら @test(sake win::shlwapi::find::tests::the_tables_hold_the_measured_classes)
///
/// 篩型で絞らない: 単位はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(CodePage, u16) -> Weight)]
fn weight(locale: CodePage, unit: u16) -> Weight {
    let kinds: &[KindRun] = match locale {
        CodePage::Japanese => &KINDS_JAPANESE,
        CodePage::Western => &KINDS_WESTERN,
    };
    let kind = kinds.get(kinds.partition_point(|run| run.to < unit)).filter(|run| run.from <= unit).map(|run| run.kind);
    match kind {
        None => Weight::Plain,
        Some(Kind::Ignored) => Weight::Ignored,
        Some(Kind::Loose) => Weight::Loose,
        Some(Kind::Mark) => mark_group(unit).map_or(Weight::Loose, Weight::Mark),
    }
}

/// 比べる字にする。
///
/// # 契約
/// - 後: 書いた字 `code` の、単位 `unit` の [`class`]・[`weight`] と、印の前にあるときの種類 [`before`] (日本語の設定だけが漢字を受け継ぐ。値は仲間に直す) @test(sake win::shlwapi::find::tests::marks_follow_the_measured_previous_letters)
///
/// 篩型で絞らない: 単位はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(CodePage, First, u16, u16) -> Letter)]
fn letter(locale: CodePage, first: First, code: u16, unit: u16) -> Letter {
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
///
/// 篩型で絞らない: 列はどの長さでも (読むだけ)
#[flux_rs::spec(fn(&[u8], CodePage) -> Option<Vec<Piece>>)]
fn pieces_of_bytes(bytes: &[u8], code_page: CodePage) -> Option<Vec<Piece>> {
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
///
/// 篩型で絞らない: 列はどの長さでも (写すだけ)
#[flux_rs::spec(fn(&[u16]) -> Vec<Piece>)]
fn pieces_of_units(units: &[u16]) -> Vec<Piece> {
    units.iter().enumerate().map(|(at, &unit)| Piece { at, code: unit, unit, head: unit, pair: false }).collect()
}

/// 探した答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Found {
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
///
/// 篩型で絞らない: 列はどの長さでも (写すだけ)
#[flux_rs::spec(fn(&[Piece], CodePage, First) -> Vec<Letter>)]
fn letters(pieces: &[Piece], locale: CodePage, first: First) -> Vec<Letter> {
    pieces.iter().map(|piece| letter(locale, first, piece.code, piece.unit)).collect()
}

/// 字の列の長さ (族の単位の数)。
///
/// # 契約
/// - 後: 終わりの字の初めの位置と幅の和 (2 バイトの字は 2) @kani(find_window_lengths)
///
/// 篩型で絞らない: 列はどの長さでも (読むだけ)
#[flux_rs::spec(fn(&[Piece]) -> usize)]
fn units_of(pieces: &[Piece]) -> usize {
    pieces.last().map_or(0, |piece| piece.at.saturating_add(piece.width()))
}

impl Piece {
    /// 字の幅 (族の単位の数)。
    ///
    /// # 契約
    /// - 後: 先頭のバイトを上に置いた 2 バイトの字は 2、他は 1 @kani(find_window_lengths)
    ///
    /// 篩型で絞らない: 字はどの値でも (比べるだけ)
    #[flux_rs::spec(fn(Self) -> usize)]
    const fn width(self) -> usize {
        if self.pair { 2 } else { 1 }
    }
}

/// `text` の `index` 番目の字からの列が `sought` と同じか。`sought` の長さ `len` (族の単位の数) で切った列を比べる。
///
/// A の StrStrI と StrRStrI は、探す側のバイトの数で切った列を比べるので、2 バイトの字の途中で切れることがある (932 の
/// `a%83a` の中の `a%83` は 0 で見つかる。guest/strgrid.ja-golden の sa33)。
///
/// # 契約
/// - 拒む: 答えが測っていない重みで決まるなら `None`
/// - 後: 初めの字が違えば偽。他は、切った列 (途中で切れた字は先頭のバイトだけの字) の [`begins`] @test(sake win::shlwapi::find::tests::the_rules_match_the_windows_grids)
///
/// 篩型で絞らない: 列と位置はどの値でも (列の外なら空の列)
#[flux_rs::spec(fn(&[Piece], usize, &[Letter], usize, First, CodePage) -> Option<bool>)]
fn begins_at(text: &[Piece], index: usize, sought: &[Letter], len: usize, first: First, locale: CodePage) -> Option<bool> {
    let rest = text.get(index..).unwrap_or_default();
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
///
/// 篩型で絞らない: 列はどの長さでも (読むだけ)
#[flux_rs::spec(fn(&[Piece], &[Piece], First, CodePage) -> Found)]
fn find_first(text: &[Piece], wanted: &[Piece], first: First, locale: CodePage) -> Found {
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
///
/// 篩型で絞らない: 列はどの長さでも (読むだけ)
#[flux_rs::spec(fn(&[Piece], &[Piece], CodePage) -> (Found, bool))]
fn find_alone(text: &[Piece], wanted: &[Piece], locale: CodePage) -> (Found, bool) {
    if wanted.is_empty() {
        return (Found::Missing, false);
    }
    let letters_of_text = letters(text, locale, First::Unit);
    let sought = letters(wanted, locale, First::Unit);
    let mut sorted = false;
    for (index, piece) in text.iter().enumerate() {
        let answer = begins_alone(letters_of_text.get(index..).unwrap_or_default(), &sought);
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
///
/// 篩型で絞らない: 列と位置はどの値でも (比べるだけ)
#[flux_rs::spec(fn(&[Piece], Option<usize>, &[Piece], CodePage) -> Found)]
fn find_last(text: &[Piece], last: Option<usize>, wanted: &[Piece], locale: CodePage) -> Found {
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
///
/// 篩型で絞らない: 番地はどの値でも (範囲を確かめるだけ)
#[flux_rs::spec(fn(u32, u32, usize, bool) -> Option<usize>)]
fn offset(text: u32, last: u32, len: usize, wide: bool) -> Option<usize> {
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

/// ゲストの文字列 `at` (終わりの 0 まで) を字に分ける。長さ (族の単位の数) も返す。
///
/// # 契約
/// - 拒む: 読めない文字列、[`pieces_of_bytes`] の分けられない列は `Unsupported`。kome の失敗は `End`
/// - 後: 終わりの 0 の前までの字と長さ @test(sake::guests strgrid::the_default_host_matches_windows) @test(sake::guests strgridw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる。ゲストの状態は変えない
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, &str, Family, u32) -> Result<(Vec<Piece>, usize), End>)]
fn read_pieces(ctx: &mut Ctx<'_, '_, Shlwapi>, api: &'static str, family: Family, at: u32) -> Result<(Vec<Piece>, usize), End> {
    match family {
        Family::Ansi => {
            let mut bytes = read_bytes(ctx.process(), ctx.env(), at, Length::Terminated)?.ok_or(unsupported(api, ShlwapiCase::UnreadableText))?;
            bytes.pop();
            let pieces = pieces_of_bytes(&bytes, ctx.core().code_page).ok_or(unsupported(api, ShlwapiCase::BrokenText))?;
            Ok((pieces, bytes.len()))
        }
        Family::Wide => {
            let mut units = read_units(ctx.process(), ctx.env(), at, Length::Terminated)?.ok_or(unsupported(api, ShlwapiCase::UnreadableText))?;
            units.pop();
            Ok((pieces_of_units(&units), units.len()))
        }
    }
}

/// 関数の働き。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Op {
    /// StrStrA。
    Alone,
    /// StrStrW と StrStrI。
    First(First),
    /// StrRStrI (終わりの引数、0 は文字列の終わり)。
    Last(u32),
}

/// 初めての準備の後の最後のエラー。準備は二つあり、どちらもプロセスで一度だけ行う: A の文字列の準備 (`converted`、パスの関数と
/// 共有し、ERROR_SXS_KEY_NOT_FOUND にする) と、並べ方の準備 (`sorted`、CompareString と共有し、0 にする)。
///
/// # 契約
/// - 拒む: 今どちらの準備もしなければ `None` (変えない)
/// - 後: 両方なら、932 の StrStrA (`sorts_last`) は並べ方の準備が後で 0、他は A の準備が後で ERROR_SXS_KEY_NOT_FOUND @kani(find_first_errors) @test(sake::guests strfirsts_matches_japanese_windows) @test(sake::guests strfirsti_matches_japanese_windows)
///
/// 篩型で絞らない: 真偽を写すだけ
#[flux_rs::spec(fn(bool, bool, bool) -> Option<WinError>)]
const fn prepared(converted: bool, sorted: bool, sorts_last: bool) -> Option<WinError> {
    match (converted, sorted) {
        (false, false) => None,
        (true, false) => Some(WinError::SXS_KEY_NOT_FOUND),
        (false, true) => Some(WinError::SUCCESS),
        (true, true) => Some(if sorts_last { WinError::SUCCESS } else { WinError::SXS_KEY_NOT_FOUND }),
    }
}

/// 探す関数の本体: 文字列を読み、探し、見つかった場所のアドレスを返す。
///
/// # 契約
/// - 拒む: [`read_pieces`] の拒む文字列、文字列の外の終わりの引数、測っていない重みで決まる答えは `Unsupported`。kome の失敗は `End`
/// - 後: NULL の引数は 0。他は [`find_first`]・[`find_last`] の位置のアドレス (無ければ 0)。プロセスで初めての準備をしたら、最後のエラーは [`prepared`] @test(sake::guests strgrid::the_default_host_matches_windows) @test(sake::guests strgridw::the_default_host_matches_windows) @test(sake::guests strgrid_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 並べ方を準備済みにした後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, &str, Family, Op, u32, u32) -> Result<Reply, End>)]
fn run(ctx: &mut Ctx<'_, '_, Shlwapi>, api: &'static str, family: Family, op: Op, text: u32, wanted: u32) -> Result<Reply, End> {
    if text == 0 || wanted == 0 {
        return Ok(Reply::Return(0));
    }
    let (pieces, len) = read_pieces(ctx, api, family, text)?;
    let (sought, _) = read_pieces(ctx, api, family, wanted)?;
    let locale = ctx.core().code_page;
    let any = !pieces.is_empty();
    let splits = locale == CodePage::Japanese;
    let (found, converts, sorts) = match op {
        Op::Alone => {
            // 932 は二バイトの字を分けるのに A の準備を使い、1252 は並べ方で比べるときだけ使う (guest/strfirsta.c・strfirstx.c)。
            let (found, sorted) = find_alone(&pieces, &sought, locale);
            (found, if splits { any } else { sorted }, sorted)
        }
        Op::First(first) => {
            // StrStrW は、探す側の初めの字がどこかにあるときだけ並べ方を使う (guest/strfirstm.c)。
            let compared = match first {
                First::Class => any,
                First::Unit => sought.first().is_some_and(|head| pieces.iter().any(|piece| piece.code == head.code)),
            };
            (find_first(&pieces, &sought, first, locale), any, compared)
        }
        Op::Last(last) => {
            let end = if last == 0 { None } else { Some(offset(text, last, len, family == Family::Wide).ok_or(unsupported(api, ShlwapiCase::LastOutsideText))?) };
            let compared = any && !sought.is_empty() && end != Some(0);
            (find_last(&pieces, end, &sought, locale), compared, compared)
        }
    };
    let converted = family == Family::Ansi && converts && ctx.dll_mut().first.begin_ansi();
    let sorted = sorts && needs::first_compare(ctx)?;
    if let Some(error) = prepared(converted, sorted, splits && op == Op::Alone) {
        ctx.set_last_error(error)?;
    }
    let place = match found {
        Found::Missing => return Ok(Reply::Return(0)),
        Found::Unmeasured => return Err(unsupported(api, ShlwapiCase::UnmeasuredWeights)),
        Found::At(place) => place,
    };
    let units = u32::try_from(place).map_err(|_| unsupported(api, ShlwapiCase::UnreadableText))?;
    let bytes = match family {
        Family::Ansi => units,
        Family::Wide => units.wrapping_mul(2),
    };
    Ok(Reply::Return(text.wrapping_add(bytes)))
}

/// StrStrA (初めの部分文字列)。
///
/// # 契約
/// - 拒む: [`run`] の拒む使い方は `Unsupported`
/// - 後: [`run`] の `Op::Alone` @test(sake::guests strgrid::the_default_host_matches_windows) @test(sake::guests strgrid_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`run`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (u32, u32)) -> Result<Reply, End>)]
fn str_str_a(ctx: &mut Ctx<'_, '_, Shlwapi>, (text, wanted): (u32, u32)) -> Result<Reply, End> {
    run(ctx, "StrStrA", Family::Ansi, Op::Alone, text, wanted)
}

/// StrStrW (初めの部分文字列)。
///
/// # 契約
/// - 拒む: [`run`] の拒む使い方は `Unsupported`
/// - 後: [`run`] の `Op::First(First::Unit)` @test(sake::guests strgridw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`run`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (u32, u32)) -> Result<Reply, End>)]
fn str_str_w(ctx: &mut Ctx<'_, '_, Shlwapi>, (text, wanted): (u32, u32)) -> Result<Reply, End> {
    run(ctx, "StrStrW", Family::Wide, Op::First(First::Unit), text, wanted)
}

/// StrStrIA (大小を区別しない初めの部分文字列)。
///
/// # 契約
/// - 拒む: [`run`] の拒む使い方は `Unsupported`
/// - 後: [`run`] の `Op::First(First::Class)` @test(sake::guests strgrid::the_default_host_matches_windows) @test(sake::guests strgrid_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`run`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (u32, u32)) -> Result<Reply, End>)]
fn str_str_i_a(ctx: &mut Ctx<'_, '_, Shlwapi>, (text, wanted): (u32, u32)) -> Result<Reply, End> {
    run(ctx, "StrStrIA", Family::Ansi, Op::First(First::Class), text, wanted)
}

/// StrStrIW (大小を区別しない初めの部分文字列)。
///
/// # 契約
/// - 拒む: [`run`] の拒む使い方は `Unsupported`
/// - 後: [`run`] の `Op::First(First::Class)` @test(sake::guests strgridw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`run`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (u32, u32)) -> Result<Reply, End>)]
fn str_str_i_w(ctx: &mut Ctx<'_, '_, Shlwapi>, (text, wanted): (u32, u32)) -> Result<Reply, End> {
    run(ctx, "StrStrIW", Family::Wide, Op::First(First::Class), text, wanted)
}

/// StrRStrIA (大小を区別しない最後の部分文字列)。
///
/// # 契約
/// - 拒む: [`run`] の拒む使い方は `Unsupported`
/// - 後: [`run`] の `Op::Last` @test(sake::guests strgrid::the_default_host_matches_windows) @test(sake::guests strgrid_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`run`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (u32, u32, u32)) -> Result<Reply, End>)]
fn str_rstr_i_a(ctx: &mut Ctx<'_, '_, Shlwapi>, (text, last, wanted): (u32, u32, u32)) -> Result<Reply, End> {
    run(ctx, "StrRStrIA", Family::Ansi, Op::Last(last), text, wanted)
}

/// StrRStrIW (大小を区別しない最後の部分文字列)。
///
/// # 契約
/// - 拒む: [`run`] の拒む使い方は `Unsupported`
/// - 後: [`run`] の `Op::Last` @test(sake::guests strgridw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`run`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (u32, u32, u32)) -> Result<Reply, End>)]
fn str_rstr_i_w(ctx: &mut Ctx<'_, '_, Shlwapi>, (text, last, wanted): (u32, u32, u32)) -> Result<Reply, End> {
    run(ctx, "StrRStrIW", Family::Wide, Op::Last(last), text, wanted)
}
