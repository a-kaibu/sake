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

mod matching;
use matching::{Piece, pieces_of_bytes, pieces_of_units, Found, find_first, find_alone, find_last, offset};
#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

use sake_num::{Absent, OrAbsent};
use sake::end::End;
use sake::guest::Va;
use sake::run::CodePage;
use sake::win::Reply;
use sake::win::api::{Api, api, unsupported};
use crate::cases::ShlwapiCase;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::kernel32::codepage::cp932::{self, Invalid};
use sake_kernel32::codepage::{Length, read_bytes, read_units};
use sake::win::kernel32::codepage::western_unit;

use sake_shlwapi_core::find::{Before, First, Letter, Weight, before, begins, begins_alone, begun, mark_group};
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

impl Piece {
    /// 字の幅 (族の単位の数)。
    ///
    /// # 契約
    /// - 後: 先頭のバイトを上に置いた 2 バイトの字は 2、他は 1 @kani(find_window_lengths)
    const fn width(self) -> usize {
        if self.pair { 2 } else { 1 }
    }
}

/// ゲストの文字列 `at` (終わりの 0 まで) を字に分ける。長さ (族の単位の数) も返す。
///
/// # 契約
/// - 拒む: 読めない文字列、[`pieces_of_bytes`] の分けられない列は `Unsupported`。kome の失敗は `End`
/// - 後: 終わりの 0 の前までの字と長さ @test(sake::guests strgrid::the_default_host_matches_windows) @test(sake::guests strgridw::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる。ゲストの状態は変えない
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

/// 初めての準備の後の最後のエラー。準備は二つあり、どちらもプロセスで一度だけ行う: A の文字列の字を歩くための user32 の読み込み
/// (`converted` はその値、パスの関数と共有する) と、並べ方の準備 (`sorted`、CompareString と共有し、0 にする)。
///
/// # 契約
/// - 拒む: 今どちらの準備もしなければ `None` (変えない)
/// - 後: 両方なら、932 の StrStrA (`sorts_last`) は並べ方の準備が後で 0、他は A の準備が後で `converted` の値 @kani(find_first_errors) @test(sake::guests strfirsts_matches_japanese_windows) @test(sake::guests strfirsti_matches_japanese_windows)
const fn prepared(converted: Option<WinError>, sorted: bool, sorts_last: bool) -> Option<WinError> {
    match converted {
        Some(_) if sorted && sorts_last => Some(WinError::SUCCESS),
        None if sorted => Some(WinError::SUCCESS),
        Some(_) | None => converted,
    }
}

/// 探す関数の本体: 文字列を読み、探し、見つかった場所のアドレスを返す。
///
/// # 契約
/// - 拒む: [`read_pieces`] の拒む文字列、文字列の外の終わりの引数、測っていない重みで決まる答えは `Unsupported`。kome の失敗は `End`
/// - 後: NULL の引数は 0。他は [`find_first`]・[`find_last`] の位置のアドレス (無ければ 0)。プロセスで初めての準備をしたら、最後のエラーは [`prepared`] @test(sake::guests strgrid::the_default_host_matches_windows) @test(sake::guests strgridw::the_default_host_matches_windows) @test(sake::guests strgrid_matches_japanese_windows)
/// - 失敗: 変えうる ctx — 並べ方を準備済みにした後で止まる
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
    let converted = if family == Family::Ansi && converts { needs::walk_characters(ctx, api)? } else { None };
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
/// - 失敗: 変えうる ctx — [`run`] の失敗
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (Va, Va)) -> Result<Reply, End>)]
fn str_str_a(ctx: &mut Ctx<'_, '_, Shlwapi>, (text, wanted): (Va, Va)) -> Result<Reply, End> {
    run(ctx, "StrStrA", Family::Ansi, Op::Alone, text.get(), wanted.get())
}

/// StrStrW (初めの部分文字列)。
///
/// # 契約
/// - 拒む: [`run`] の拒む使い方は `Unsupported`
/// - 後: [`run`] の `Op::First(First::Unit)` @test(sake::guests strgridw::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — [`run`] の失敗
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (Va, Va)) -> Result<Reply, End>)]
fn str_str_w(ctx: &mut Ctx<'_, '_, Shlwapi>, (text, wanted): (Va, Va)) -> Result<Reply, End> {
    run(ctx, "StrStrW", Family::Wide, Op::First(First::Unit), text.get(), wanted.get())
}

/// StrStrIA (大小を区別しない初めの部分文字列)。
///
/// # 契約
/// - 拒む: [`run`] の拒む使い方は `Unsupported`
/// - 後: [`run`] の `Op::First(First::Class)` @test(sake::guests strgrid::the_default_host_matches_windows) @test(sake::guests strgrid_matches_japanese_windows)
/// - 失敗: 変えうる ctx — [`run`] の失敗
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (Va, Va)) -> Result<Reply, End>)]
fn str_str_i_a(ctx: &mut Ctx<'_, '_, Shlwapi>, (text, wanted): (Va, Va)) -> Result<Reply, End> {
    run(ctx, "StrStrIA", Family::Ansi, Op::First(First::Class), text.get(), wanted.get())
}

/// StrStrIW (大小を区別しない初めの部分文字列)。
///
/// # 契約
/// - 拒む: [`run`] の拒む使い方は `Unsupported`
/// - 後: [`run`] の `Op::First(First::Class)` @test(sake::guests strgridw::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — [`run`] の失敗
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (Va, Va)) -> Result<Reply, End>)]
fn str_str_i_w(ctx: &mut Ctx<'_, '_, Shlwapi>, (text, wanted): (Va, Va)) -> Result<Reply, End> {
    run(ctx, "StrStrIW", Family::Wide, Op::First(First::Class), text.get(), wanted.get())
}

/// StrRStrIA (大小を区別しない最後の部分文字列)。
///
/// # 契約
/// - 拒む: [`run`] の拒む使い方は `Unsupported`
/// - 後: [`run`] の `Op::Last` @test(sake::guests strgrid::the_default_host_matches_windows) @test(sake::guests strgrid_matches_japanese_windows)
/// - 失敗: 変えうる ctx — [`run`] の失敗
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (Va, Va, Va)) -> Result<Reply, End>)]
fn str_rstr_i_a(ctx: &mut Ctx<'_, '_, Shlwapi>, (text, last, wanted): (Va, Va, Va)) -> Result<Reply, End> {
    run(ctx, "StrRStrIA", Family::Ansi, Op::Last(last.get()), text.get(), wanted.get())
}

/// StrRStrIW (大小を区別しない最後の部分文字列)。
///
/// # 契約
/// - 拒む: [`run`] の拒む使い方は `Unsupported`
/// - 後: [`run`] の `Op::Last` @test(sake::guests strgridw::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — [`run`] の失敗
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (Va, Va, Va)) -> Result<Reply, End>)]
fn str_rstr_i_w(ctx: &mut Ctx<'_, '_, Shlwapi>, (text, last, wanted): (Va, Va, Va)) -> Result<Reply, End> {
    run(ctx, "StrRStrIW", Family::Wide, Op::Last(last.get()), text.get(), wanted.get())
}
