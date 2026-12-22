//! パスの `.` と `..` を畳む関数と、有るかを調べる関数 (shlwapi の `PathCanonicalizeW`・`PathFileExistsW`)。
//!
//! PathCanonicalizeW の規則は Windows 実機 (guest/pathcanon.golden・pathcanon5.golden: 五つの字 `a` `\` `/` `:` `.` の長さ 5 までの全ての
//! 並び 3906 個と、頭と尾の組 528 個、長さの境) の全ての行と一致する。
//! - 区切りは `\` だけ。部分がちょうど `.` か `..` のときだけ畳む。
//! - `\\?\UNC\` は `\\`、`\\?\X:` は `X:` にする (他の `\\?\` はそのまま)。
//! - それまでの結果が根 (`\`・`\\`・`X:\`) ならその `\` を残し、`..` はそれより上へ行かない。
//! - 終わりの `.` は全て落とす (`*` の直後の一つは残す)。`X:` だけになれば `\` を足し、空になれば `\`。
//! - 256 単位を超える部分があるか、途中の結果が 259 単位を超えれば、結果は空で ERROR_FILENAME_EXCED_RANGE。
//! - 成功は最後のエラーを変えない。NULL はどちらの引数でも ERROR_INVALID_PARAMETER。
//!
//! PathFileExistsW (guest/attrex.golden) は GetFileAttributesW が答えを持つかどうかで、失敗の最後のエラーも同じ。NULL は
//! FALSE で、最後のエラーを変えない。

use crate::end::End;
use crate::guest::Va;
use crate::win::Reply;
use crate::win::abi::{self, Guest};
use crate::win::api::{Api, FALSE, TRUE, api, unsupported};
use crate::win::cases::ShlwapiCase;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::kernel32::codepage::{Length, read_units};

use super::{Shlwapi, needs};

/// パスを畳む関数と、有るかを調べる関数。
pub static APIS: [Api; 2] = [
    api!(Shlwapi, "PathCanonicalizeW", path_canonicalize_w),
    api!(Shlwapi, "PathFileExistsW", path_file_exists_w),
];

/// 結果の単位の数の上限 (終わりの 0 を除く MAX_PATH)。
const MOST_UNITS: usize = 259;
/// 部分の単位の数の上限。
const MOST_COMPONENT: usize = 256;
/// `\` の単位。
const BACKSLASH: u16 = 0x5C;
/// `.` の単位。
const DOT: u16 = 0x2E;
/// `:` の単位。
const COLON: u16 = 0x3A;
/// `*` の単位。
const STAR: u16 = 0x2A;
/// `\\?\`。
const VERBATIM: &[u16] = &[BACKSLASH, BACKSLASH, 0x3F, BACKSLASH];

/// ドライブの字か。
///
/// # 契約
/// - 後: ASCII の英字なら真 @kani(canon_roots)
///
/// 篩型で絞らない: 単位は u16 の全ての値をとる
#[flux_rs::sig(fn(u16) -> bool)]
const fn letter(unit: u16) -> bool {
    matches!(unit, 0x41..=0x5A | 0x61..=0x7A)
}

/// `text` がちょうど根か。
///
/// # 契約
/// - 後: `\`・`\\`・`X:\` なら真 @test(sake::guests pathcanon::the_default_host_matches_windows) @kani(canon_roots)
///
/// 篩型で絞らない: 単位は u16 の全ての値をとる
#[flux_rs::sig(fn(&[u16]) -> bool)]
const fn is_root(text: &[u16]) -> bool {
    match text {
        [BACKSLASH] | [BACKSLASH, BACKSLASH] => true,
        [drive, COLON, BACKSLASH] => letter(*drive),
        _ => false,
    }
}

/// 部分の種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Part {
    /// `.`。
    Here,
    /// `..`。
    Up,
    /// 他の名前 (空も)。
    Name,
}

/// 部分 `part` の種類。
///
/// # 契約
/// - 後: ちょうど `.` なら `Here`、`..` なら `Up`、他は `Name` @kani(canon_roots)
///
/// 篩型で絞らない: 単位は u16 の全ての値をとる
#[flux_rs::sig(fn(&[u16]) -> Part)]
const fn part_of(part: &[u16]) -> Part {
    match part {
        [DOT] => Part::Here,
        [DOT, DOT] => Part::Up,
        _ => Part::Name,
    }
}

/// 頭の `\\?\` を外したパス。
///
/// # 契約
/// - 拒む: 大文字でない `UNC` は測っていないので `Err`
/// - 後: `\\?\UNC\` は `\\`、`\\?\X:` は `X:` にし、他はそのまま @test(sake::guests pathcanon::the_default_host_matches_windows)
///
/// 篩型で絞らない: パスはどの長さでも (頭を見るだけ)
#[flux_rs::sig(fn(&[u16]) -> Result<Vec<u16>, ShlwapiCase>)]
fn without_verbatim(path: &[u16]) -> Result<Vec<u16>, ShlwapiCase> {
    let Some(rest) = path.strip_prefix(VERBATIM) else { return Ok(path.to_vec()) };
    if let Some(share) = rest.strip_prefix(&[0x55, 0x4E, 0x43, BACKSLASH]) {
        return Ok([&[BACKSLASH, BACKSLASH], share].concat());
    }
    match rest {
        [0x55 | 0x75, 0x4E | 0x6E, 0x43 | 0x63, BACKSLASH, ..] => Err(ShlwapiCase::UnmeasuredVerbatimUnc),
        [drive, COLON, ..] if letter(*drive) => Ok(rest.to_vec()),
        _ => Ok(path.to_vec()),
    }
}

/// パス `path` を畳む。
///
/// # 契約
/// - 拒む: 部分か途中の結果が長すぎれば `None`、[`without_verbatim`] の拒むものは `Err`
/// - 後: 上の規則で畳んだ、空でないパス @test(sake::guests pathcanon::the_default_host_matches_windows)
///
/// 篩型で絞らない: パスはどの長さでも (畳むだけ)
#[flux_rs::sig(fn(&[u16]) -> Result<Option<Vec<u16>>, ShlwapiCase>)]
fn canonicalize(path: &[u16]) -> Result<Option<Vec<u16>>, ShlwapiCase> {
    let path = without_verbatim(path)?;
    let mut out: Vec<u16> = Vec::new();
    let mut parts = path.split(|&unit| unit == BACKSLASH);
    let mut next = parts.next();
    while let Some(part) = next {
        next = parts.next();
        let more = next.is_some();
        if part.len() > MOST_COMPONENT {
            return Ok(None);
        }
        let kind = part_of(part);
        if kind == Part::Name {
            out.extend_from_slice(part);
        } else if !out.is_empty() && !is_root(&out) {
            // 前の `\` を外し、`..` なら前の部分もその前の `\` ごと外す。
            out.pop();
            if kind == Part::Up {
                out.truncate(out.iter().rposition(|&unit| unit == BACKSLASH).unwrap_or(0));
            }
        } else {
            // 根か初めの `.`・`..` は、後ろの `\` ごと無くす。
            continue;
        }
        if more {
            out.push(BACKSLASH);
        }
        if out.len() > MOST_UNITS {
            return Ok(None);
        }
    }
    while out.last() == Some(&DOT) && out.iter().nth_back(1) != Some(&STAR) {
        out.pop();
    }
    match out.as_slice() {
        [] | [_, COLON] => out.push(BACKSLASH),
        _ => {}
    }
    Ok(Some(out))
}

/// # 契約
/// - 拒む: 読めないパスと書けない結果の入れ物、大文字でない `\\?\UNC\` は `Unsupported`。kome の失敗は `End`
/// - 後: NULL の引数は FALSE と ERROR_INVALID_PARAMETER。畳んだパスと終わりの 0 を書いて TRUE (最後のエラーは変えない)、長すぎれば終わりの 0 だけを書いて FALSE と ERROR_FILENAME_EXCED_RANGE @test(sake::guests pathcanon::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::sig(fn(&mut Ctx<Shlwapi>, (u32, u32)) -> Result<Reply, End>)]
fn path_canonicalize_w(ctx: &mut Ctx<'_, '_, Shlwapi>, (result, path): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "PathCanonicalizeW";
    if result == 0 || path == 0 {
        return ctx.fail(WinError::INVALID_PARAMETER, FALSE);
    }
    let mut units = read_units(ctx.process(), ctx.env(), path, Length::Terminated)?.ok_or(unsupported(API, ShlwapiCase::UnreadablePath))?;
    units.pop();
    ctx.dll_mut().first.wide_called();
    let folded = canonicalize(&units).map_err(|case| unsupported(API, case))?;
    let bytes: Vec<u8> = folded.iter().flatten().chain(&[0]).flat_map(|unit| unit.to_le_bytes()).collect();
    abi::write_bytes(ctx.process(), ctx.env(), Va::new(result), &bytes).or_unsupported(API, ShlwapiCase::UnwritablePath)?;
    match folded {
        Some(_) => Ok(Reply::Return(TRUE)),
        None => ctx.fail(WinError::FILENAME_EXCED_RANGE, FALSE),
    }
}

/// # 契約
/// - 拒む: GetFileAttributesW の拒む名前
/// - 後: NULL は FALSE (最後のエラーは変えない)。名前のファイルかディレクトリが有れば TRUE (最後のエラーは変えない)、無ければ GetFileAttributesW と同じ最後のエラーで FALSE @test(sake::guests attrex::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::sig(fn(&mut Ctx<Shlwapi>, (u32,)) -> Result<Reply, End>)]
fn path_file_exists_w(ctx: &mut Ctx<'_, '_, Shlwapi>, (path,): (u32,)) -> Result<Reply, End> {
    if path == 0 {
        return Ok(Reply::Return(FALSE));
    }
    ctx.dll_mut().first.wide_called();
    needs::file_exists(ctx, "PathFileExistsW", path)
}

#[cfg(kani)]
mod proofs;
