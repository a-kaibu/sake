//! URL の部分を取る `UrlGetPart` と、スキームを付ける `UrlApplyScheme` (A と W)。
//!
//! 規則は [`rules`] (純な関数) にあり、Windows 実機の格子 (guest/urlgrid.h と guest/urlchars.h。英語版の CI と日本語版の 808) と
//! 全ての行で照らす。
//!
//! 測った決まり:
//! - URL・バッファ・大きさのどれかが NULL か、大きさが 0 なら E_INVALIDARG。
//! - 答えの長さと終わりの 0 が大きさに収まらなければ、要る大きさを書いて E_POINTER (バッファは変えない)。収まれば長さを書いて S_OK。
//! - UrlGetPart の空の部分は、W は S_OK、A は S_FALSE (どちらも空の列と長さ 0 を書く)。
//! - UrlApplyScheme は、付けないときは S_FALSE で何も書かない。
//! - A は既定の ANSI コードページの間を往復する (変換できない列は置き換えの文字になる)。長さはバイトの数。空の URL の A だけが、最後の
//!   エラーを ERROR_INVALID_PARAMETER にする。他は最後のエラーを変えない。

mod rules;
#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

use crate::end::End;
use crate::guest::Va;
use crate::win::Reply;
use crate::win::api::{Api, api, unsupported};
use crate::win::args::{DataLength, Flags, InfoClass};
use crate::win::cases::ShlwapiCase;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::kernel32::codepage::{Length, ansi, read_bytes, read_units};

use self::rules::{Applied, Part, Refusal, applied, file_url, part};
use super::Shlwapi;
use super::blocks::converted;

/// URL の関数。
pub static APIS: [Api; 4] = [
    api!(Shlwapi, "UrlApplySchemeA", typed url_apply_scheme_a),
    api!(Shlwapi, "UrlApplySchemeW", typed url_apply_scheme_w),
    api!(Shlwapi, "UrlGetPartA", typed url_get_part_a),
    api!(Shlwapi, "UrlGetPartW", typed url_get_part_w),
];

/// S_OK。
const S_OK: u32 = 0;
/// S_FALSE。
const S_FALSE: u32 = 1;
/// E_INVALIDARG。
const E_INVALIDARG: u32 = 0x8007_0057;
/// E_FAIL。
const E_FAIL: u32 = 0x8000_4005;
/// E_POINTER。
const E_POINTER: u32 = 0x8000_4003;
/// E_UNEXPECTED。
const E_UNEXPECTED: u32 = 0x8000_FFFF;
/// URL_PARTFLAG_KEEPSCHEME。
const KEEP_SCHEME: u32 = 1;

/// 文字列の族。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Family {
    /// A の関数 (既定の ANSI コードページのバイト)。
    Ansi,
    /// W の関数 (UTF-16 の単位)。
    Wide,
}

/// ゲストの出力先: バッファと、大きさの引数。
#[derive(Clone, Copy, Debug)]
struct Output {
    /// バッファ。
    buffer: u32,
    /// 大きさの引数の番地。
    size: u32,
}

/// 番号 `number` の部分。
///
/// # 契約
/// - 拒む: 0 は E_INVALIDARG、7 からは E_UNEXPECTED
/// - 後: 1 から 6 の部分 @kani(url_answers) @test(sake::guests urlgridw::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (比べるだけ)
const fn part_of(number: u32) -> Result<Part, u32> {
    match number {
        0 => Err(E_INVALIDARG),
        1 => Ok(Part::Scheme),
        2 => Ok(Part::Host),
        3 => Ok(Part::User),
        4 => Ok(Part::Password),
        5 => Ok(Part::Port),
        6 => Ok(Part::Query),
        _ => Err(E_UNEXPECTED),
    }
}

/// 長さ `len` の答えを大きさ `room` に書くときの、大きさの引数に書く値と、書けるか。
///
/// # 契約
/// - 拒む: 長さに 1 を足すと 32 ビットに収まらなければ `None`
/// - 後: 終わりの 0 まで収まれば長さと真、収まらなければ要る大きさと偽 @kani(url_answers) @test(sake::guests urlgridw::the_default_host_matches_windows)
///
/// 篩型で絞らない: 大きさはどの値でも (比べるだけ)
fn fitted(len: usize, room: u32) -> Option<(u32, bool)> {
    let len = u32::try_from(len).ok()?;
    let whole = len.checked_add(1)?;
    Some(if whole <= room { (len, true) } else { (whole, false) })
}

/// URL の部分 `which` の列 (`keep` なら宛先の部分の前にスキームと `:` を置く)。
///
/// # 契約
/// - 拒む: 宛先の無い URL は E_FAIL、宛先に無い部分は E_INVALIDARG
/// - 後: [`part`] の範囲の列。スキームは小文字。file の宛先と、スキームと問い合わせの前には何も置かない @test(sake win::shlwapi::url::tests::the_url_rules_match_the_windows_grid)
///
/// 篩型で絞らない: 列はどの長さでも (写すだけ)
fn part_text(url: &[u16], which: Part, keep: bool) -> Result<Vec<u16>, u32> {
    let span = part(url, which).map_err(|refusal| match refusal {
        Refusal::Fail => E_FAIL,
        Refusal::Absent => E_INVALIDARG,
    })?;
    let text = url.get(span.from..span.to).unwrap_or_default();
    let scheme = rules::scheme_end(url).and_then(|end| url.get(..end)).unwrap_or_default();
    let lower = |units: &[u16]| -> Vec<u16> { units.iter().map(|&unit| u8::try_from(unit).map_or(unit, |byte| u16::from(byte.to_ascii_lowercase()))).collect() };
    Ok(match which {
        Part::Scheme => lower(text),
        Part::Query => text.to_vec(),
        Part::Host | Part::User | Part::Password | Part::Port => {
            if !keep || rules::kind_of(scheme) == rules::Kind::File {
                text.to_vec()
            } else {
                let mut kept = lower(scheme);
                kept.push(u16::from(b':'));
                kept.extend_from_slice(text);
                kept
            }
        }
    })
}

/// 旗 `flags` の UrlApplyScheme の列。
///
/// # 契約
/// - 拒む: 付けないなら `None` (S_FALSE)
/// - 後: [`applied`] の列 @test(sake win::shlwapi::url::tests::the_url_rules_match_the_windows_grid) @test(sake win::shlwapi::url::tests::the_rules_match_the_windows_characters)
///
/// 篩型で絞らない: 列はどの長さでも (写すだけ)
fn applied_text(url: &[u16], flags: u32) -> Option<Vec<u16>> {
    match applied(url, flags) {
        Applied::Kept => None,
        Applied::File { skip } => Some(file_url(url.get(skip..).unwrap_or_default())),
        Applied::Prefixed { scheme, skip } => {
            let mut text: Vec<u16> = scheme.encode_utf16().collect();
            text.extend_from_slice(url.get(skip..).unwrap_or_default());
            Some(text)
        }
    }
}

/// ゲストの URL を読む。A の空の URL は最後のエラーを ERROR_INVALID_PARAMETER にする。
///
/// # 契約
/// - 拒む: 読めない列は `Unsupported`、kome の失敗は `End`
/// - 後: 終わりの 0 の前までの単位 (A は [`converted`]) @test(sake::guests urlgrid::the_default_host_matches_windows) @test(sake::guests urlgrid_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, &str, Family, u32) -> Result<Vec<u16>, End>)]
fn read_url(ctx: &mut Ctx<'_, '_, Shlwapi>, api: &'static str, family: Family, url: u32) -> Result<Vec<u16>, End> {
    let unreadable = unsupported(api, ShlwapiCase::UnreadableText);
    match family {
        Family::Ansi => {
            let mut bytes = read_bytes(ctx.process(), ctx.env(), url, Length::Terminated)?.ok_or(unreadable.clone())?;
            bytes.pop();
            if bytes.is_empty() {
                ctx.set_last_error(WinError::INVALID_PARAMETER)?;
            }
            converted(&bytes, ctx.core().code_page).ok_or(unreadable)
        }
        Family::Wide => {
            let mut units = read_units(ctx.process(), ctx.env(), url, Length::Terminated)?.ok_or(unreadable)?;
            units.pop();
            Ok(units)
        }
    }
}

/// 答えの列 `text` と長さを出力先に書く (大きさは `room`)。
///
/// # 契約
/// - 拒む: 1252 に無い文字の A と、32 ビットに収まらない長さは `Unsupported`、kome の失敗は `End`。書けない出力先はアクセス違反の答え
/// - 後: [`fitted`] の値を大きさの引数に書き、収まればバッファに終わりの 0 まで書いて `done`、収まらなければ E_POINTER @test(sake::guests urlgrid::the_default_host_matches_windows) @test(sake::guests urlgridw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 列はどの長さでも (大きさを確かめて写すだけ)
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, &str, Family, Output, u32, &[u16], u32) -> Result<Reply, End>)]
fn write_text(ctx: &mut Ctx<'_, '_, Shlwapi>, api: &'static str, family: Family, out: Output, room: u32, text: &[u16], done: u32) -> Result<Reply, End> {
    let (len, bytes): (usize, Vec<u8>) = match family {
        Family::Ansi => {
            let mut bytes = ansi(text, ctx.core().code_page).ok_or(unsupported(api, ShlwapiCase::UnmappableText))?;
            let len = bytes.len();
            bytes.push(0);
            (len, bytes)
        }
        Family::Wide => (text.len(), text.iter().chain(core::iter::once(&0)).flat_map(|unit| unit.to_le_bytes()).collect()),
    };
    let (value, fits) = fitted(len, room).ok_or(unsupported(api, ShlwapiCase::UnmappableText))?;
    if fits && let Err(raise) = ctx.write_or_raise(Va::new(out.buffer), &bytes)? {
        return Ok(raise);
    }
    Ok(match ctx.write_or_raise(Va::new(out.size), &value.to_le_bytes())? {
        Err(raise) => raise,
        Ok(()) if fits => Reply::Return(done),
        Ok(()) => Reply::Return(E_POINTER),
    })
}

/// 引数を確かめ、大きさの引数と URL を読む。
///
/// # 契約
/// - 拒む: NULL の引数か 0 の大きさは E_INVALIDARG の答え、読めない大きさの引数はアクセス違反の答え。[`read_url`] の拒むもの
/// - 後: 大きさと URL @test(sake::guests urlgridw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`read_url`] の失敗
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, &str, Family, u32, Output) -> Result<Result<(u32, Vec<u16>), Reply>, End>)]
fn opened(ctx: &mut Ctx<'_, '_, Shlwapi>, api: &'static str, family: Family, url: u32, out: Output) -> Result<Result<(u32, Vec<u16>), Reply>, End> {
    if url == 0 || out.buffer == 0 || out.size == 0 {
        return Ok(Err(Reply::Return(E_INVALIDARG)));
    }
    match ctx.read_or_raise::<u32>(Va::new(out.size))? {
        Ok(0) => Ok(Err(Reply::Return(E_INVALIDARG))),
        Ok(room) => Ok(Ok((room, read_url(ctx, api, family, url)?))),
        Err(raise) => Ok(Err(raise)),
    }
}

/// UrlGetPart の本体。
///
/// # 契約
/// - 拒む: [`opened`] と [`write_text`] の拒むもの
/// - 後: 部分の列を書いて S_OK (A の空の部分は S_FALSE)。無い部分は何も書かずに失敗の値 @test(sake::guests urlgrid::the_default_host_matches_windows) @test(sake::guests urlgridw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, &str, Family, u32, Output, u32, u32) -> Result<Reply, End>)]
fn get_part(ctx: &mut Ctx<'_, '_, Shlwapi>, api: &'static str, family: Family, url: u32, out: Output, which: u32, flags: u32) -> Result<Reply, End> {
    let (room, units) = match opened(ctx, api, family, url, out)? {
        Ok(opened) => opened,
        Err(reply) => return Ok(reply),
    };
    let text = match part_of(which).and_then(|which| part_text(&units, which, flags & KEEP_SCHEME != 0)) {
        Ok(text) => text,
        Err(failure) => return Ok(Reply::Return(failure)),
    };
    let done = if text.is_empty() && family == Family::Ansi { S_FALSE } else { S_OK };
    write_text(ctx, api, family, out, room, &text, done)
}

/// UrlApplyScheme の本体。
///
/// # 契約
/// - 拒む: [`opened`] と [`write_text`] の拒むもの
/// - 後: [`applied_text`] の列を書いて S_OK。付けないなら何も書かずに S_FALSE @test(sake::guests urlgrid::the_default_host_matches_windows) @test(sake::guests urlgridw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, &str, Family, u32, Output, u32) -> Result<Reply, End>)]
fn apply_scheme(ctx: &mut Ctx<'_, '_, Shlwapi>, api: &'static str, family: Family, url: u32, out: Output, flags: u32) -> Result<Reply, End> {
    let (room, units) = match opened(ctx, api, family, url, out)? {
        Ok(opened) => opened,
        Err(reply) => return Ok(reply),
    };
    match applied_text(&units, flags) {
        Some(text) => write_text(ctx, api, family, out, room, &text, S_OK),
        None => Ok(Reply::Return(S_FALSE)),
    }
}

/// UrlApplySchemeA。
///
/// # 契約
/// - 拒む: [`apply_scheme`] の拒むもの
/// - 後: `Family::Ansi` の [`apply_scheme`] @test(sake::guests urlgrid::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`apply_scheme`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (Va, Va, DataLength, Flags)) -> Result<Reply, End>)]
fn url_apply_scheme_a(ctx: &mut Ctx<'_, '_, Shlwapi>, (url, buffer, size, flags): (Va, Va, DataLength, Flags)) -> Result<Reply, End> {
    apply_scheme(ctx, "UrlApplySchemeA", Family::Ansi, url.get(), Output { buffer: buffer.get(), size: size.0 }, flags.0)
}

/// UrlApplySchemeW。
///
/// # 契約
/// - 拒む: [`apply_scheme`] の拒むもの
/// - 後: `Family::Wide` の [`apply_scheme`] @test(sake::guests urlgridw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`apply_scheme`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (Va, Va, DataLength, Flags)) -> Result<Reply, End>)]
fn url_apply_scheme_w(ctx: &mut Ctx<'_, '_, Shlwapi>, (url, buffer, size, flags): (Va, Va, DataLength, Flags)) -> Result<Reply, End> {
    apply_scheme(ctx, "UrlApplySchemeW", Family::Wide, url.get(), Output { buffer: buffer.get(), size: size.0 }, flags.0)
}

/// UrlGetPartA。
///
/// # 契約
/// - 拒む: [`get_part`] の拒むもの
/// - 後: `Family::Ansi` の [`get_part`] @test(sake::guests urlgrid::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`get_part`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (Va, Va, DataLength, InfoClass, Flags)) -> Result<Reply, End>)]
fn url_get_part_a(ctx: &mut Ctx<'_, '_, Shlwapi>, (url, buffer, size, which, flags): (Va, Va, DataLength, InfoClass, Flags)) -> Result<Reply, End> {
    get_part(ctx, "UrlGetPartA", Family::Ansi, url.get(), Output { buffer: buffer.get(), size: size.0 }, which.0, flags.0)
}

/// UrlGetPartW。
///
/// # 契約
/// - 拒む: [`get_part`] の拒むもの
/// - 後: `Family::Wide` の [`get_part`] @test(sake::guests urlgridw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`get_part`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (Va, Va, DataLength, InfoClass, Flags)) -> Result<Reply, End>)]
fn url_get_part_w(ctx: &mut Ctx<'_, '_, Shlwapi>, (url, buffer, size, which, flags): (Va, Va, DataLength, InfoClass, Flags)) -> Result<Reply, End> {
    get_part(ctx, "UrlGetPartW", Family::Wide, url.get(), Output { buffer: buffer.get(), size: size.0 }, which.0, flags.0)
}
