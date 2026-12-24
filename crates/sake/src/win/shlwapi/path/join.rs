//! shlwapi の道筋をつなぐ関数 (PathCanonicalize・PathCombine・PathAppend) と、道筋の先を調べる関数 (PathIsDirectory・
//! PathFileExists)。
//!
//! 規則は [`super::rules`] の純な関数にあり、ここはゲストの文字列を読み、規則が書いた単位を出力の先へ書く。測ったのは
//! guest/pathjoin.h と guest/pathpfx.h の格子。

use crate::end::End;
use crate::guest::Va;
use crate::win::Reply;
use crate::win::abi::{self, Guest};
use crate::win::api::{Api, FALSE, TRUE, api};
use crate::win::cases::ShlwapiCase;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::kernel32::look::Looked;

use super::rules::{self, Buffer, Form};
use super::{Family, begin, read_any};
use crate::win::shlwapi::{Shlwapi, needs};

/// 道筋をつなぐ関数と、道筋の先を調べる関数。
pub static APIS: [Api; 10] = [
    api!(Shlwapi, "PathCanonicalizeA", typed path_canonicalize_a),
    api!(Shlwapi, "PathCanonicalizeW", typed path_canonicalize_w),
    api!(Shlwapi, "PathCombineA", typed path_combine_a),
    api!(Shlwapi, "PathCombineW", typed path_combine_w),
    api!(Shlwapi, "PathAppendA", typed path_append_a),
    api!(Shlwapi, "PathAppendW", typed path_append_w),
    api!(Shlwapi, "PathIsDirectoryA", typed path_is_directory_a),
    api!(Shlwapi, "PathIsDirectoryW", typed path_is_directory_w),
    api!(Shlwapi, "PathFileExistsA", typed path_file_exists_a),
    api!(Shlwapi, "PathFileExistsW", typed path_file_exists_w),
];

/// FILE_ATTRIBUTE_DIRECTORY。
const DIRECTORY: u32 = 0x10;

/// 族 `family` の文字列の形。
///
/// # 契約
/// - 後: A は既定の ANSI コードページのバイト、W は UTF-16 の単位 @test(sake::guests pathjoin_matches_japanese_windows)
///
/// 篩型で絞らない: 列挙子を写すだけ
const fn form_of(ctx: &Ctx<'_, '_, Shlwapi>, family: Family) -> Form {
    match family {
        Family::Ansi => Form::Ansi(ctx.core().code_page),
        Family::Wide => Form::Wide,
    }
}

/// 規則が書いた単位を出力の先 `to` の初めから全て書く。
///
/// # 契約
/// - 拒む: 書けなければ `Unsupported`。kome の失敗は `End`
/// - 後: 書いた単位 (終わりの 0 より後ろに残る単位も) が並ぶ @test(sake::guests pathjoin::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, &str, Family, u32, &Buffer) -> Result<(), End>)]
fn write_out(ctx: &mut Ctx<'_, '_, Shlwapi>, api: &'static str, family: Family, to: u32, out: &Buffer) -> Result<(), End> {
    let bytes: Vec<u8> = match family {
        // A の単位はゲストのバイトか規則が足す ASCII の字なので、下のバイトがそのバイト。
        Family::Ansi => out.units().iter().map(|&unit| unit.to_le_bytes()[0]).collect(),
        Family::Wide => out.units().iter().flat_map(|&unit| unit.to_le_bytes()).collect(),
    };
    abi::write_bytes(ctx.process(), ctx.env(), Va::new(to), &bytes).or_unsupported(api, ShlwapiCase::UnwritablePath)
}

/// `value` を返し、`error` があれば最後のエラーにする。
///
/// # 契約
/// - 拒む: 最後のエラーを書けなければ `End`
/// - 後: 返り値は `value` @test(sake::guests pathjoin::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: 値はどれでも (写すだけ)
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, Option<WinError>, u32) -> Result<Reply, End>)]
fn answer(ctx: &mut Ctx<'_, '_, Shlwapi>, error: Option<WinError>, value: u32) -> Result<Reply, End> {
    match error {
        Some(error) => ctx.fail(error, value),
        None => Ok(Reply::Return(value)),
    }
}

/// PathCanonicalize の本体。
///
/// # 契約
/// - 拒む: 読めない・書けない文字列は `Unsupported`
/// - 後: 出力か道筋が NULL なら ERROR_INVALID_PARAMETER で FALSE (出力があれば空の文字列にする)。他は [`rules::canonicalize`] の書いた単位を書き、畳めれば TRUE、畳めなければ ERROR_FILENAME_EXCED_RANGE で FALSE @test(sake::guests pathjoin::the_default_host_matches_windows) @test(sake::guests pathjoinw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, &str, Family, u32, u32) -> Result<Reply, End>)]
fn canonicalize(ctx: &mut Ctx<'_, '_, Shlwapi>, api: &'static str, family: Family, to: u32, path: u32) -> Result<Reply, End> {
    if to == 0 || path == 0 {
        if to != 0 {
            write_out(ctx, api, family, to, &Buffer::new(&[]))?;
        }
        return ctx.fail(WinError::INVALID_PARAMETER, FALSE);
    }
    let text = read_any(ctx, api, family, path)?;
    let first = begin(ctx, api, family, !text.is_empty())?;
    let mut out = Buffer::blank();
    let done = rules::canonicalize(form_of(ctx, family), &text, &mut out);
    write_out(ctx, api, family, to, &out)?;
    answer(ctx, if done { first } else { Some(WinError::FILENAME_EXCED_RANGE) }, u32::from(done))
}

/// PathCombine の本体。
///
/// # 契約
/// - 拒む: 読めない・書けない文字列は `Unsupported`
/// - 後: 出力が NULL なら NULL。両方の道筋が NULL なら出力を空にして NULL。片方だけの NULL は空の文字列と同じ。他は [`rules::combine`] の書いた単位を書き、つなげれば出力の番地、つなげなければ NULL。初めの呼び出しの他は最後のエラーを変えない @test(sake::guests pathjoin::the_default_host_matches_windows) @test(sake::guests pathjoinw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, &str, Family, u32, u32, u32) -> Result<Reply, End>)]
fn combine(ctx: &mut Ctx<'_, '_, Shlwapi>, api: &'static str, family: Family, to: u32, left: u32, right: u32) -> Result<Reply, End> {
    if to == 0 {
        return Ok(Reply::Return(0));
    }
    if left == 0 && right == 0 {
        write_out(ctx, api, family, to, &Buffer::new(&[]))?;
        return Ok(Reply::Return(0));
    }
    let [left, right] = [read_or_empty(ctx, api, family, left)?, read_or_empty(ctx, api, family, right)?];
    let first = begin(ctx, api, family, !(left.is_empty() && right.is_empty()))?;
    let mut out = Buffer::blank();
    let done = rules::combine(form_of(ctx, family), &left, &right, &mut out);
    write_out(ctx, api, family, to, &out)?;
    answer(ctx, first, if done { to } else { 0 })
}

/// 文字列 `at` を読む (NULL は空の文字列)。
///
/// # 契約
/// - 拒む: [`read_any`] の拒むもの
/// - 後: NULL なら空、他は終わりの 0 の前までの単位 @test(sake::guests pathjoin::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる。ゲストの状態は変えない
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, &str, Family, u32) -> Result<Vec<u16>, End>)]
fn read_or_empty(ctx: &mut Ctx<'_, '_, Shlwapi>, api: &'static str, family: Family, at: u32) -> Result<Vec<u16>, End> {
    if at == 0 { Ok(Vec::new()) } else { read_any(ctx, api, family, at) }
}

/// PathAppend の本体。
///
/// # 契約
/// - 拒む: 読めない・書けない文字列は `Unsupported`
/// - 後: どちらかが NULL なら何もせずに FALSE。他は [`rules::append`] の書いた単位を `path` に書き、つなげれば TRUE、つなげなければ FALSE。初めの呼び出しの他は最後のエラーを変えない @test(sake::guests pathjoin::the_default_host_matches_windows) @test(sake::guests pathjoinw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, &str, Family, u32, u32) -> Result<Reply, End>)]
fn append(ctx: &mut Ctx<'_, '_, Shlwapi>, api: &'static str, family: Family, path: u32, more: u32) -> Result<Reply, End> {
    if path == 0 || more == 0 {
        return Ok(Reply::Return(FALSE));
    }
    let [left, right] = [read_any(ctx, api, family, path)?, read_any(ctx, api, family, more)?];
    let first = begin(ctx, api, family, !(left.is_empty() && right.is_empty()))?;
    let mut out = Buffer::new(&left);
    let done = rules::append(form_of(ctx, family), &left, &right, &mut out);
    write_out(ctx, api, family, path, &out)?;
    answer(ctx, first, u32::from(done))
}

/// 道筋の先を調べる関数の本体: 属性があれば `found` の答え、無ければ FALSE。
///
/// # 契約
/// - 拒む: [`needs::file_look`] の拒むもの
/// - 後: NULL なら最後のエラーを変えずに FALSE。属性があれば `found` (属性)、無ければ GetFileAttributes の最後のエラーで FALSE @test(sake::guests pathjoin::the_default_host_matches_windows) @test(sake::guests pathjoinw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 記憶域を見る途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, &str, Family, u32, fn(u32) -> u32) -> Result<Reply, End>)]
fn look(ctx: &mut Ctx<'_, '_, Shlwapi>, api: &'static str, family: Family, path: u32, found: fn(u32) -> u32) -> Result<Reply, End> {
    if path == 0 {
        return Ok(Reply::Return(FALSE));
    }
    match needs::file_look(ctx, api, path, family == Family::Wide)? {
        Looked::There(seen) => Ok(Reply::Return(found(seen.attributes))),
        Looked::Fail(error) => ctx.fail(error, FALSE),
        Looked::Raise(reply) => Ok(reply),
    }
}

/// PathIsDirectory の答え: 属性の FILE_ATTRIBUTE_DIRECTORY のビット (真でも 1 でなく 0x10)。
///
/// # 契約
/// - 後: ディレクトリなら 0x10、他は 0 @kani(path_look_answers) @test(sake::guests pathjoin::the_default_host_matches_windows)
///
/// 篩型で絞らない: 属性はどの値でも (ビットを取るだけ)
pub(super) const fn directory_answer(bits: u32) -> u32 {
    bits & DIRECTORY
}

/// PathFileExists の答え: 属性があれば TRUE。
///
/// # 契約
/// - 後: どの属性でも TRUE @kani(path_look_answers) @test(sake::guests pathjoin::the_default_host_matches_windows)
///
/// 篩型で絞らない: 属性はどの値でも (見ない)
pub(super) const fn exists_answer(_bits: u32) -> u32 {
    TRUE
}

/// PathCanonicalizeA (`.` と `..` を畳んだ道筋)。
///
/// # 契約
/// - 拒む: [`canonicalize`] の拒む使い方は `Unsupported`
/// - 後: [`canonicalize`] の答え @test(sake::guests pathjoin::the_default_host_matches_windows) @test(sake::guests pathjoin_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`canonicalize`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (Va, Va)) -> Result<Reply, End>)]
fn path_canonicalize_a(ctx: &mut Ctx<'_, '_, Shlwapi>, (to, path): (Va, Va)) -> Result<Reply, End> {
    canonicalize(ctx, "PathCanonicalizeA", Family::Ansi, to.get(), path.get())
}

/// PathCanonicalizeW (`.` と `..` を畳んだ道筋)。
///
/// # 契約
/// - 拒む: [`canonicalize`] の拒む使い方は `Unsupported`
/// - 後: [`canonicalize`] の答え @test(sake::guests pathjoinw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`canonicalize`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (Va, Va)) -> Result<Reply, End>)]
fn path_canonicalize_w(ctx: &mut Ctx<'_, '_, Shlwapi>, (to, path): (Va, Va)) -> Result<Reply, End> {
    canonicalize(ctx, "PathCanonicalizeW", Family::Wide, to.get(), path.get())
}

/// PathCombineA (二つの道筋をつないで畳む)。
///
/// # 契約
/// - 拒む: [`combine`] の拒む使い方は `Unsupported`
/// - 後: [`combine`] の答え @test(sake::guests pathjoin::the_default_host_matches_windows) @test(sake::guests pathjoin_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`combine`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (Va, Va, Va)) -> Result<Reply, End>)]
fn path_combine_a(ctx: &mut Ctx<'_, '_, Shlwapi>, (to, left, right): (Va, Va, Va)) -> Result<Reply, End> {
    combine(ctx, "PathCombineA", Family::Ansi, to.get(), left.get(), right.get())
}

/// PathCombineW (二つの道筋をつないで畳む)。
///
/// # 契約
/// - 拒む: [`combine`] の拒む使い方は `Unsupported`
/// - 後: [`combine`] の答え @test(sake::guests pathjoinw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`combine`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (Va, Va, Va)) -> Result<Reply, End>)]
fn path_combine_w(ctx: &mut Ctx<'_, '_, Shlwapi>, (to, left, right): (Va, Va, Va)) -> Result<Reply, End> {
    combine(ctx, "PathCombineW", Family::Wide, to.get(), left.get(), right.get())
}

/// PathAppendA (その場で道筋を足して畳む)。
///
/// # 契約
/// - 拒む: [`append`] の拒む使い方は `Unsupported`
/// - 後: [`append`] の答え @test(sake::guests pathjoin::the_default_host_matches_windows) @test(sake::guests pathjoin_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`append`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (Va, Va)) -> Result<Reply, End>)]
fn path_append_a(ctx: &mut Ctx<'_, '_, Shlwapi>, (path, more): (Va, Va)) -> Result<Reply, End> {
    append(ctx, "PathAppendA", Family::Ansi, path.get(), more.get())
}

/// PathAppendW (その場で道筋を足して畳む)。
///
/// # 契約
/// - 拒む: [`append`] の拒む使い方は `Unsupported`
/// - 後: [`append`] の答え @test(sake::guests pathjoinw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`append`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (Va, Va)) -> Result<Reply, End>)]
fn path_append_w(ctx: &mut Ctx<'_, '_, Shlwapi>, (path, more): (Va, Va)) -> Result<Reply, End> {
    append(ctx, "PathAppendW", Family::Wide, path.get(), more.get())
}

/// PathIsDirectoryA (ディレクトリがあるか)。
///
/// # 契約
/// - 拒む: [`look`] の拒む使い方は `Unsupported`
/// - 後: [`look`] の答え @test(sake::guests pathjoin::the_default_host_matches_windows) @test(sake::guests pathjoin_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`look`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (Va,)) -> Result<Reply, End>)]
fn path_is_directory_a(ctx: &mut Ctx<'_, '_, Shlwapi>, (path,): (Va,)) -> Result<Reply, End> {
    look(ctx, "PathIsDirectoryA", Family::Ansi, path.get(), directory_answer)
}

/// PathIsDirectoryW (ディレクトリがあるか)。
///
/// # 契約
/// - 拒む: [`look`] の拒む使い方は `Unsupported`
/// - 後: [`look`] の答え @test(sake::guests pathjoinw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`look`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (Va,)) -> Result<Reply, End>)]
fn path_is_directory_w(ctx: &mut Ctx<'_, '_, Shlwapi>, (path,): (Va,)) -> Result<Reply, End> {
    look(ctx, "PathIsDirectoryW", Family::Wide, path.get(), directory_answer)
}

/// PathFileExistsA (ファイルかディレクトリがあるか)。
///
/// # 契約
/// - 拒む: [`look`] の拒む使い方は `Unsupported`
/// - 後: [`look`] の答え @test(sake::guests pathjoin::the_default_host_matches_windows) @test(sake::guests pathjoin_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`look`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (Va,)) -> Result<Reply, End>)]
fn path_file_exists_a(ctx: &mut Ctx<'_, '_, Shlwapi>, (path,): (Va,)) -> Result<Reply, End> {
    look(ctx, "PathFileExistsA", Family::Ansi, path.get(), exists_answer)
}

/// PathFileExistsW (ファイルかディレクトリがあるか)。
///
/// # 契約
/// - 拒む: [`look`] の拒む使い方は `Unsupported`
/// - 後: [`look`] の答え @test(sake::guests pathjoinw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`look`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (Va,)) -> Result<Reply, End>)]
fn path_file_exists_w(ctx: &mut Ctx<'_, '_, Shlwapi>, (path,): (Va,)) -> Result<Reply, End> {
    look(ctx, "PathFileExistsW", Family::Wide, path.get(), exists_answer)
}
