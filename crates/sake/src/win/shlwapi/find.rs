//! shlwapi の部分文字列を探す関数 (StrStr・StrStrI・StrRStrI の A と W)。
//!
//! 規則は [`rules`] (純な関数) にあり、Windows 実機の格子 (guest/strgrid.h: 英語版の CI と日本語版の 808) と全ての行で
//! 照らす。ここはゲストの文字列を読み、字に分け、見つかった場所のアドレスを返す。
//!
//! 測った決まり (guest/strgrid.golden・strgridw.golden・strgrid.ja-golden):
//! - NULL の引数の答えは NULL。最後のエラーは変えない。
//! - StrStr は単位のまま比べる。A の 932 は先頭のバイトと次のバイトを一つの字として歩き、2 バイト目からは見つけない。空の
//!   探す側は NULL。
//! - StrStrI は並べ方で同じとみなす字を区別しない。空の探す側は、無視される字 (U+00AD など) の初めの所を返し、無ければ NULL。
//! - StrRStrI は、終わりの位置より前から始まる最後のものを返す (見つかった列は終わりの位置を越えてよい)。空の探す側は NULL。
//! - StrStrI と StrRStrI が、プロセスで初めて字を比べるとき (CompareStringA・lstrcmpiA と同じ準備) は、最後のエラーが 0 になる。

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
use crate::win::kernel32::codepage::cp932::{self, Invalid};
use crate::win::kernel32::codepage::{Length, read_bytes, read_units, western_unit};

use self::rules::{Letter, Weight, begins, mark_group};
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

/// 分けた字: 初めの位置 (族の単位の数) と、族の単位を並べた値 (2 バイトの字は先頭のバイトが上)、比べる UTF-16 の単位。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Piece {
    /// 初めの位置。
    at: usize,
    /// 元の値。
    raw: u16,
    /// UTF-16 の単位。
    unit: u16,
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

/// 並べ方の地域の、単位 `unit` の仲間。
///
/// # 契約
/// - 後: 日本語の設定は guest/strfoldja.txt、英語の設定は guest/strfold0.golden から strfold7.golden の表の値 (無ければ自分) @test(sake win::shlwapi::find::tests::the_tables_hold_the_measured_classes)
///
/// 篩型で絞らない: 単位はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(CodePage, u16) -> u16)]
fn class(locale: CodePage, unit: u16) -> u16 {
    let own = match locale {
        CodePage::Japanese => listed(&CLASSES_JAPANESE, unit),
        CodePage::Western => None,
    };
    own.or_else(|| listed(&CLASSES_WESTERN, unit)).unwrap_or(unit)
}

/// 単位 `unit` の働き。
///
/// # 契約
/// - 後: 印なら [`mark_group`]、guest/strkind.golden の表の働き、無ければ平ら @test(sake win::shlwapi::find::tests::the_tables_hold_the_measured_classes)
///
/// 篩型で絞らない: 単位はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(u16) -> Weight)]
fn weight(unit: u16) -> Weight {
    if let Some(group) = mark_group(unit) {
        return Weight::Mark(group);
    }
    let index = KINDS.partition_point(|run| run.to < unit);
    match KINDS.get(index) {
        Some(run) if run.from <= unit => match run.kind {
            Kind::Ignored => Weight::Ignored,
            Kind::Loose => Weight::Loose,
        },
        Some(_) | None => Weight::Plain,
    }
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
        let (raw, unit, after) = match (code_page, trail) {
            (CodePage::Western, _) => (u16::from(first), western_unit(first), next),
            (CodePage::Japanese, Some(trail)) if trail < 0x40 => return None,
            (CodePage::Japanese, Some(trail)) => {
                let (unit, _) = cp932::decode_one(first, &[trail], Invalid::Replace).ok()?;
                (u16::from_be_bytes([first, trail]), unit, next.saturating_add(1))
            }
            (CodePage::Japanese, None) => (u16::from(first), cp932::decode_one(first, &[], Invalid::Replace).ok()?.0, next),
        };
        pieces.push(Piece { at, raw, unit });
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
    units.iter().enumerate().map(|(at, &unit)| Piece { at, raw: unit, unit }).collect()
}

/// 字の列を、比べる形にする。
///
/// # 契約
/// - 後: 字ごとの単位・仲間・働き @test(sake win::shlwapi::find::tests::the_rules_match_the_windows_grids)
///
/// 篩型で絞らない: 列はどの長さでも (写すだけ)
#[flux_rs::spec(fn(&[Piece], CodePage) -> Vec<Letter>)]
fn letters(pieces: &[Piece], locale: CodePage) -> Vec<Letter> {
    pieces.iter().map(|piece| Letter { unit: piece.unit, class: class(locale, piece.unit), weight: weight(piece.unit) }).collect()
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

/// `text` の中の、単位のまま `wanted` と同じ初めの列の位置 (StrStr)。
///
/// # 契約
/// - 後: 空の `wanted` は無い。他は、字の初めから始まる最も前の一致 @test(sake win::shlwapi::find::tests::the_rules_match_the_windows_grids)
///
/// 篩型で絞らない: 列はどの長さでも (読むだけ)
#[flux_rs::spec(fn(&[Piece], &[Piece]) -> Found)]
fn find_exact(text: &[Piece], wanted: &[Piece]) -> Found {
    if wanted.is_empty() {
        return Found::Missing;
    }
    for (index, piece) in text.iter().enumerate() {
        let rest = text.get(index..).unwrap_or_default();
        if rest.len() >= wanted.len() && rest.iter().zip(wanted).all(|(a, b)| a.raw == b.raw) {
            return Found::At(piece.at);
        }
    }
    Found::Missing
}

/// `text` の中の、大小を区別せずに `wanted` と同じ初めの列の位置 (StrStrI)。
///
/// # 契約
/// - 後: 空の `wanted` は初めの無視される字の位置 (無ければ無い)。他は [`begins`] が真の最も前の位置で、それより前に決まらない所があれば `Unmeasured` @test(sake win::shlwapi::find::tests::the_rules_match_the_windows_grids)
///
/// 篩型で絞らない: 列はどの長さでも (読むだけ)
#[flux_rs::spec(fn(&[Piece], &[Piece], CodePage) -> Found)]
fn find_folded(text: &[Piece], wanted: &[Piece], locale: CodePage) -> Found {
    let (units, sought) = (letters(text, locale), letters(wanted, locale));
    for (index, piece) in text.iter().enumerate() {
        let rest = units.get(index..).unwrap_or_default();
        let hit = if sought.is_empty() { Some(rest.first().is_some_and(|letter| letter.weight == Weight::Ignored)) } else { begins(rest, &sought) };
        match hit {
            Some(true) => return Found::At(piece.at),
            Some(false) => {}
            None => return Found::Unmeasured,
        }
    }
    Found::Missing
}

/// `text` の中の、位置 `last` (族の単位の数、`None` は終わり) より前から始まり、大小を区別せずに `wanted` と同じ最後の列の位置
/// (StrRStrI)。
///
/// # 契約
/// - 後: 空の `wanted` は無い。他は [`begins`] が真の最も後ろの位置で、それより後ろに決まらない所があれば `Unmeasured` @test(sake win::shlwapi::find::tests::the_rules_match_the_windows_grids)
///
/// 篩型で絞らない: 列と位置はどの値でも (比べるだけ)
#[flux_rs::spec(fn(&[Piece], Option<usize>, &[Piece], CodePage) -> Found)]
fn find_last_folded(text: &[Piece], last: Option<usize>, wanted: &[Piece], locale: CodePage) -> Found {
    if wanted.is_empty() {
        return Found::Missing;
    }
    let (units, sought) = (letters(text, locale), letters(wanted, locale));
    for (index, piece) in text.iter().enumerate().rev() {
        if last.is_some_and(|last| piece.at >= last) {
            continue;
        }
        match begins(units.get(index..).unwrap_or_default(), &sought) {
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
    /// StrStr。
    Exact,
    /// StrStrI。
    Folded,
    /// StrRStrI (終わりの引数、0 は文字列の終わり)。
    LastFolded(u32),
}

/// 探す関数の本体: 文字列を読み、探し、見つかった場所のアドレスを返す。
///
/// # 契約
/// - 拒む: [`read_pieces`] の拒む文字列、文字列の外の終わりの引数、測っていない重みで決まる答えは `Unsupported`。kome の失敗は `End`
/// - 後: NULL の引数は 0。他は [`find_exact`]・[`find_folded`]・[`find_last_folded`] の位置のアドレス (無ければ 0)。大小を区別しない関数が字を比べるのがプロセスで初めてなら、最後のエラーを 0 にする @test(sake::guests strgrid::the_default_host_matches_windows) @test(sake::guests strgridw::the_default_host_matches_windows) @test(sake::guests strgrid_matches_japanese_windows)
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
    let (found, compared) = match op {
        Op::Exact => (find_exact(&pieces, &sought), false),
        Op::Folded => (find_folded(&pieces, &sought, locale), !pieces.is_empty()),
        Op::LastFolded(last) => {
            let end = if last == 0 { None } else { Some(offset(text, last, len, family == Family::Wide).ok_or(unsupported(api, ShlwapiCase::LastOutsideText))?) };
            (find_last_folded(&pieces, end, &sought, locale), !pieces.is_empty() && !sought.is_empty() && end != Some(0))
        }
    };
    if compared {
        needs::first_compare(ctx)?;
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
/// - 後: [`run`] の `Op::Exact` @test(sake::guests strgrid::the_default_host_matches_windows) @test(sake::guests strgrid_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`run`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (u32, u32)) -> Result<Reply, End>)]
fn str_str_a(ctx: &mut Ctx<'_, '_, Shlwapi>, (text, wanted): (u32, u32)) -> Result<Reply, End> {
    run(ctx, "StrStrA", Family::Ansi, Op::Exact, text, wanted)
}

/// StrStrW (初めの部分文字列)。
///
/// # 契約
/// - 拒む: [`run`] の拒む使い方は `Unsupported`
/// - 後: [`run`] の `Op::Exact` @test(sake::guests strgridw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`run`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (u32, u32)) -> Result<Reply, End>)]
fn str_str_w(ctx: &mut Ctx<'_, '_, Shlwapi>, (text, wanted): (u32, u32)) -> Result<Reply, End> {
    run(ctx, "StrStrW", Family::Wide, Op::Exact, text, wanted)
}

/// StrStrIA (大小を区別しない初めの部分文字列)。
///
/// # 契約
/// - 拒む: [`run`] の拒む使い方は `Unsupported`
/// - 後: [`run`] の `Op::Folded` @test(sake::guests strgrid::the_default_host_matches_windows) @test(sake::guests strgrid_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`run`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (u32, u32)) -> Result<Reply, End>)]
fn str_str_i_a(ctx: &mut Ctx<'_, '_, Shlwapi>, (text, wanted): (u32, u32)) -> Result<Reply, End> {
    run(ctx, "StrStrIA", Family::Ansi, Op::Folded, text, wanted)
}

/// StrStrIW (大小を区別しない初めの部分文字列)。
///
/// # 契約
/// - 拒む: [`run`] の拒む使い方は `Unsupported`
/// - 後: [`run`] の `Op::Folded` @test(sake::guests strgridw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`run`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (u32, u32)) -> Result<Reply, End>)]
fn str_str_i_w(ctx: &mut Ctx<'_, '_, Shlwapi>, (text, wanted): (u32, u32)) -> Result<Reply, End> {
    run(ctx, "StrStrIW", Family::Wide, Op::Folded, text, wanted)
}

/// StrRStrIA (大小を区別しない最後の部分文字列)。
///
/// # 契約
/// - 拒む: [`run`] の拒む使い方は `Unsupported`
/// - 後: [`run`] の `Op::LastFolded` @test(sake::guests strgrid::the_default_host_matches_windows) @test(sake::guests strgrid_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`run`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (u32, u32, u32)) -> Result<Reply, End>)]
fn str_rstr_i_a(ctx: &mut Ctx<'_, '_, Shlwapi>, (text, last, wanted): (u32, u32, u32)) -> Result<Reply, End> {
    run(ctx, "StrRStrIA", Family::Ansi, Op::LastFolded(last), text, wanted)
}

/// StrRStrIW (大小を区別しない最後の部分文字列)。
///
/// # 契約
/// - 拒む: [`run`] の拒む使い方は `Unsupported`
/// - 後: [`run`] の `Op::LastFolded` @test(sake::guests strgridw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`run`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (u32, u32, u32)) -> Result<Reply, End>)]
fn str_rstr_i_w(ctx: &mut Ctx<'_, '_, Shlwapi>, (text, last, wanted): (u32, u32, u32)) -> Result<Reply, End> {
    run(ctx, "StrRStrIW", Family::Wide, Op::LastFolded(last), text, wanted)
}
