//! 完全な名前 (kernel32 の `GetFullPathNameA`・`GetFullPathNameW`)。
//!
//! 名前を開かずに、文字だけで畳む (guest/fullname.golden・guest/fullpathw.golden)。
//! - 頭は、`\\サーバー\共有`、`\\?\`・`\\.\`、`X:\`、`\` (現在のドライブ)、`X:` (現在のドライブなら現在のディレクトリ、他は大文字にした
//!   ドライブの根)、他は現在のディレクトリ。`..` は頭より上へ行かない。
//! - 区切りは `\` と `/` で、`\` にして続きを一つにする。
//! - 終わりの部分は点と空白を全て落とし (空になれば区切りで終わる名前)、途中の部分は前が点でない終わりの点を一つだけ落とす。
//! - DOS のデバイスの名前 (終わりの点・空白・コロンを除いて比べる) は `\\.\` を付けただけの名前になる。道筋の中では `NUL` だけがデバイス。
//! - 使えない字 (`*`・`?`) も無いドライブもそのまま。成功は最後のエラーを変えず、空の名前は ERROR_INVALID_NAME で 0。
//!
//! A 版は、名前を UTF-16 にして同じに畳み、既定の ANSI コードページのバイトへ戻す。

use crate::end::End;
use crate::guest::Va;
use crate::host::HostPath;
use crate::win::abi::{self, Guest};
use crate::win::api::{Api, api, unsupported};
use crate::win::cases::Kernel32Case;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::kernel32::Kernel32;
use crate::win::kernel32::names::{NamePage, name_page};
use crate::win::kernel32::path::{answer_units, BACKSLASH, COLON, DOT, MAX_PATH_CHARS, PathError, SPACE, ascii_eq, current_units, decode, is_device, separator, terminated};
use crate::win::{Reply, access_violation, state};

/// 完全な名前の関数。
pub static APIS: [Api; 2] = [
    api!(Kernel32, "GetFullPathNameA", get_full_path_name_a),
    api!(Kernel32, "GetFullPathNameW", get_full_path_name_w),
];

/// W 版の名前の単位の数の上限 (UNICODE_STRING に入る長さ)。
const MOST_UNITS: usize = 32766;
/// `\\.\`。
const DEVICE: &[u16] = &[BACKSLASH, BACKSLASH, DOT, BACKSLASH];
/// `?`。
const QUESTION: u16 = 0x3F;

/// 完全な名前 (T は UTF-16 の単位か ANSI のバイト、終わりの 0 を含めない)。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Full<T> {
    /// 名前。
    pub bytes: Vec<T>,
    /// 最後の部分の始まりの位置。頭だけの名前、区切りで終わる名前、デバイスの名前には無い。
    pub part: Option<usize>,
    /// 畳む前の、頭から名前の終わりまでの UTF-16 の長さ (デバイスの名前は 0)。
    pub joined: usize,
}

/// 名前の頭: そこより上へは戻らない部分と、その後に続く部分。
struct Rooted<'a> {
    /// 頭 (区切りで終わるか、`\\サーバー\共有`)。
    root: Vec<u16>,
    /// 頭の後の、現在のディレクトリの部分。
    base: Vec<u16>,
    /// 名前の残り。
    rest: &'a [u16],
    /// 畳む前の、頭から名前の終わりまでの長さ。
    joined: usize,
}

/// `text` の `at` からの部分 (次の区切りまで) の終わりの位置。
///
/// # 契約
/// - 後: `at` 以後の最初の区切りの位置、無ければ長さ @test(sake::guests fullname::the_default_host_matches_windows)
///
/// 篩型で絞らない: 位置はどの値でも (範囲の外なら長さ)
#[flux_rs::spec(fn(&[u16], usize) -> usize)]
fn part_end(text: &[u16], at: usize) -> usize {
    text.iter().skip(at).position(|&unit| separator(unit)).map_or(text.len(), |len| at.saturating_add(len))
}

/// 名前 `name` の頭と残り。
///
/// # 契約
/// - 後: 上の頭の規則の [`Rooted`] @test(sake::guests fullname::the_default_host_matches_windows)
///
/// 篩型で絞らない: 名前はゲストの単位で、どの長さでも
#[flux_rs::spec(fn(&[u16], &HostPath) -> Rooted)]
fn rooted<'a>(name: &'a [u16], current: &HostPath) -> Rooted<'a> {
    let at = |index: usize| name.get(index).copied();
    let is_separator = |index: usize| at(index).is_some_and(separator);
    let here = current_units(current);
    let (drive_root, base) = here.split_at_checked(3).unwrap_or((&here, &[]));
    let after = |from: usize| name.get(from..).unwrap_or_default();
    // 頭が名前に書いてあれば、長さは名前の長さ。
    let absolute = |root: Vec<u16>, from: usize| Rooted { root, base: Vec::new(), rest: after(from), joined: name.len() };
    // 書いていない頭は、続く部分との間に区切りを足す。
    let relative = |root: Vec<u16>, base: &[u16], from: usize| {
        let head = root.len().saturating_add(if base.is_empty() { 0 } else { base.len().saturating_add(1) });
        Rooted { root, base: base.to_vec(), rest: after(from), joined: head.saturating_add(after(from).len()) }
    };
    if is_separator(0) && is_separator(1) {
        if let Some(mark @ (DOT | QUESTION)) = at(2)
            && (is_separator(3) || at(3).is_none())
        {
            return absolute(vec![BACKSLASH, BACKSLASH, mark, BACKSLASH], 4);
        }
        let share = part_end(name, part_end(name, 2).saturating_add(1));
        let written = name.get(..share).unwrap_or_default();
        return absolute(written.iter().map(|&unit| if separator(unit) { BACKSLASH } else { unit }).collect(), share);
    }
    if is_separator(0) {
        return relative(drive_root.to_vec(), &[], 1);
    }
    if let (Some(drive), Some(COLON)) = (at(0), at(1)) {
        if is_separator(2) {
            return absolute(vec![drive, COLON, BACKSLASH], 3);
        }
        if upper(drive) != upper(drive_root.first().copied().unwrap_or_default()) {
            // 他のドライブの現在のディレクトリは、移っていなければその根 (sake のドライブは C: だけ)。
            return relative(vec![upper(drive), COLON, BACKSLASH], &[], 2);
        }
        return relative(drive_root.to_vec(), base, 2);
    }
    relative(drive_root.to_vec(), base, 0)
}

/// ASCII の小文字を大文字にした単位。
///
/// # 契約
/// - 後: `a` から `z` は大文字、他はそのまま @kani(full_path_parts)
///
/// 篩型で絞らない: 単位はゲストの値で、u16 の全ての値をとる
#[flux_rs::sig(fn(u16) -> u16)]
const fn upper(unit: u16) -> u16 {
    if matches!(unit, 0x61..=0x7A) { unit ^ 0x20 } else { unit }
}

/// 途中の部分 `part` の残す長さ: 前が点でない終わりの点を一つだけ落とす。
///
/// # 契約
/// - 後: 2 単位以上で終わりが点、その前が点でなければ長さ - 1、他は長さ @test(sake::guests fullpathw::the_default_host_matches_windows) @kani(full_path_parts)
///
/// 篩型で絞らない: 部分はゲストの単位で、どの長さでも
#[flux_rs::spec(fn(&[u16]) -> usize)]
const fn inner_len(part: &[u16]) -> usize {
    match part {
        [.., before, DOT] if *before != DOT => part.len().saturating_sub(1),
        _ => part.len(),
    }
}

/// 終わりの部分 `part` の残す長さ: 終わりの点と空白を全て落とす。
///
/// # 契約
/// - 後: 点でも空白でもない最後の単位の次の位置、無ければ 0 @test(sake::guests fullpathw::the_default_host_matches_windows) @kani(full_path_parts)
///
/// 篩型で絞らない: 部分はゲストの単位で、どの長さでも
#[flux_rs::spec(fn(&[u16]) -> usize)]
fn last_len(part: &[u16]) -> usize {
    part.iter().rposition(|unit| !matches!(*unit, DOT | SPACE)).map_or(0, |at| at.saturating_add(1))
}

/// 名前 `name` が DOS のデバイスなら、そのデバイスの名前。
///
/// # 契約
/// - 拒む: 拡張子の付いたものと UNC と `\\.\`・`\\?\` の名前は `None`
/// - 後: 終わりの点・空白・コロンを除いた名前の全体がデバイスの名前か、ドライブか現在のディレクトリからの名前の最後の部分が `NUL` なら、その部分 @test(sake::guests fullname::the_default_host_matches_windows)
///
/// 篩型で絞らない: 名前はゲストの単位で、どの長さでも
#[flux_rs::spec(fn(&[u16]) -> Option<&[u16]>)]
fn device(name: &[u16]) -> Option<&[u16]> {
    let kept = name.iter().rposition(|unit| !matches!(*unit, DOT | SPACE | COLON)).map_or(0, |at| at.saturating_add(1));
    let name = name.get(..kept).unwrap_or_default();
    if name.iter().take(2).filter(|&&unit| separator(unit)).count() == 2 {
        return None;
    }
    if is_whole(name) && !name.contains(&DOT) && (is_device(name) || raised_port(name)) {
        return Some(name);
    }
    let last = name.rsplit(|&unit| separator(unit)).next().unwrap_or(name);
    let last = if is_whole(name) && last.get(1) == Some(&COLON) { last.get(2..).unwrap_or_default() } else { last };
    ascii_eq(last, b"NUL").then_some(last)
}

/// 名前 `name` に区切りが無いか。
///
/// # 契約
/// - 後: 区切りの単位を含まない
///
/// 篩型で絞らない: 名前はゲストの単位で、どの長さでも
#[flux_rs::spec(fn(&[u16]) -> bool)]
fn is_whole(name: &[u16]) -> bool {
    !name.iter().copied().any(separator)
}

/// 名前 `name` が、番号を上付きの 1・2・3 で書いたポートの名前か。
///
/// # 契約
/// - 後: `COM` か `LPT` (大文字と小文字を区別しない) に U+00B9・U+00B2・U+00B3 の一つが続く @test(sake::guests fullname::the_default_host_matches_windows)
///
/// 篩型で絞らない: 名前はゲストの単位で、どの長さでも
#[flux_rs::spec(fn(&[u16]) -> bool)]
fn raised_port(name: &[u16]) -> bool {
    let (head, digit) = name.split_at_checked(3).unwrap_or((name, &[]));
    (ascii_eq(head, b"COM") || ascii_eq(head, b"LPT")) && matches!(digit, [0xB9 | 0xB2 | 0xB3])
}

/// UTF-16 の名前 `name` の、現在のディレクトリ `current` での完全な名前。
///
/// # 契約
/// - 拒む: 空か空白だけの名前と、畳む前の長さが 32766 単位を超える名前は `None`
/// - 後: 上の規則で畳んだ名前と、最後の部分の始まり @test(sake::guests fullname::the_default_host_matches_windows) @test(sake::guests fullpathw::the_default_host_matches_windows)
///
/// 篩型で絞らない: 名前はゲストの単位で、どの長さでも
#[flux_rs::spec(fn(&[u16], &HostPath) -> Option<Full<u16>>)]
pub(in crate::win) fn full_units(name: &[u16], current: &HostPath) -> Option<Full<u16>> {
    if name.iter().all(|&unit| unit == SPACE) {
        return None;
    }
    if let Some(part) = device(name) {
        return Some(Full { bytes: [DEVICE, part].concat(), part: None, joined: 0 });
    }
    let Rooted { root, base, rest, joined } = rooted(name, current);
    if joined > MOST_UNITS {
        return None;
    }
    let mut parts: Vec<&[u16]> = Vec::new();
    for part in base.split(|&unit| unit == BACKSLASH) {
        if !part.is_empty() {
            parts.push(part);
        }
    }
    let pieces: Vec<&[u16]> = rest.split(|&unit| separator(unit)).collect();
    let mut trailing = false;
    for (at, &piece) in pieces.iter().enumerate() {
        let last = at.saturating_add(1) == pieces.len();
        match piece {
            // 終わりの空の部分は、名前の残りがあるときだけ区切りで終わる名前にする (`dir\`)。`X:\` の根はもとから区切りで終わる。
            [] => trailing = last && !rest.is_empty(),
            [DOT] => {}
            [DOT, DOT] => {
                parts.pop();
            }
            _ => {
                parts.push(if last { piece } else { piece.get(..inner_len(piece)).unwrap_or_default() });
            }
        }
    }
    let mut units = root;
    let mut part = None;
    for piece in &parts {
        if units.last() != Some(&BACKSLASH) {
            units.push(BACKSLASH);
        }
        part = Some(units.len());
        units.extend_from_slice(piece);
    }
    if trailing && units.last() != Some(&BACKSLASH) {
        units.push(BACKSLASH);
    }
    // 終わりの点と空白は、`.` と `..` を畳んだ後の名前から落ちる (`a \.` は `a`)。
    units.truncate(last_len(&units));
    if units.last() == Some(&BACKSLASH) {
        part = None;
    }
    Some(Full { bytes: units, part, joined })
}

/// ANSI の名前 `name` の、現在のディレクトリ `current` での完全な名前。
///
/// # 契約
/// - 拒む: `decode`・[`answer_units`] の拒む名前。[`full_units`] の拒む名前は `None`
/// - 後: UTF-16 にした名前の [`full_units`] のバイトと、最後の部分の始まりのバイトの位置。日本語版 Windows 実機と同じ (guest/sjispath.ja-golden の full.*) @test(the_japanese_host_matches_japanese_windows)
///
/// 篩型で絞らない: 名前はゲストのバイトで、どの長さでも
#[flux_rs::spec(fn(&[u8], NamePage, &HostPath) -> Result<Option<Full<u8>>, PathError>)]
pub fn full_name(name: &[u8], page: NamePage, current: &HostPath) -> Result<Option<Full<u8>>, PathError> {
    let Some(Full { bytes: units, part, joined }) = full_units(&decode(name, page)?, current) else { return Ok(None) };
    let part = match part {
        Some(at) => Some(answer_units(units.get(..at).unwrap_or_default(), page.answers())?.len()),
        None => None,
    };
    Ok(Some(Full { bytes: answer_units(&units, page.answers())?, part, joined }))
}

/// 名前を文字かバイトにできなかった `error` で `api` を止める理由。
///
/// # 契約
/// - 後: 対応範囲の外の形は `api` の `Unsupported`、ゲストへ返すエラーは名前を畳むだけの関数では起きないので `state` の失敗
pub(super) fn name_error(api: &'static str, error: PathError) -> End {
    match error {
        PathError::Unsupported(case) => unsupported(api, case),
        PathError::Guest(_) => state("名前を畳むだけの関数の、ゲストへ返すエラー"),
    }
}

/// 最後の部分の位置 `part` (単位の大きさ `width` の数) の、入れ物 `buffer` の中の番地。
///
/// # 契約
/// - 拒む: 番地が 32 ビットを超えれば `state` の失敗
/// - 後: `None` は 0、他は `buffer + part * width`
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
#[flux_rs::spec(fn(u32, Option<usize>, u32) -> Result<u32, End>)]
fn part_address(buffer: u32, part: Option<usize>, width: u32) -> Result<u32, End> {
    let Some(part) = part else { return Ok(0) };
    u32::try_from(part).ok().and_then(|part| part.checked_mul(width)).and_then(|offset| buffer.checked_add(offset)).ok_or(state("名前の部分の番地"))
}

/// # 契約
/// - 拒む: 名前が収まる大きさの NULL の入れ物と、既定の ANSI コードページで読めない名前なら `Unsupported`
/// - 後: 入れ物に収まれば完全な名前と終わりの 0 を書き、名前の部分の位置を `file_part` に書いて (区切りで終われば NULL)、名前の長さを返す。収まらなければ何も書かずに終わりの 0 を含めた長さを返す。どちらも最後のエラーは変えない。NULL と空と空白だけの名前は 0 と ERROR_INVALID_NAME、32766 バイトを超える名前は 0 と ERROR_INVALID_PARAMETER、畳む前の長さが 259 を超える名前は 0 と ERROR_FILENAME_EXCED_RANGE (32766 を超えれば ERROR_INVALID_NAME) @test(sake::guests fullname::the_default_host_matches_windows) @test(the_japanese_host_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32, u32, u32, u32)) -> Result<Reply, End>)]
fn get_full_path_name_a(ctx: &mut Ctx<'_, '_, Kernel32>, (name, size, buffer, file_part): (u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "GetFullPathNameA";
    let at = ctx.at();
    if name == 0 {
        return ctx.fail(WinError::INVALID_NAME, 0);
    }
    let text = match abi::read_c_string(ctx.process(), ctx.env(), Va::new(name), MOST_UNITS.saturating_add(1)).or_raise(at)? {
        Ok(Some(text)) => text,
        Ok(None) => return ctx.fail(WinError::INVALID_PARAMETER, 0),
        Err(reply) => return Ok(reply),
    };
    let Some(full) = full_name(&text, name_page(ctx), &ctx.dll().current_dir).map_err(|error| name_error(API, error))? else {
        return ctx.fail(WinError::INVALID_NAME, 0);
    };
    if full.joined > MAX_PATH_CHARS {
        return ctx.fail(WinError::FILENAME_EXCED_RANGE, 0);
    }
    let length = u32::try_from(full.bytes.len()).map_err(|_| state("完全な名前の長さ"))?;
    if length >= size {
        return Ok(Reply::Return(length.saturating_add(1)));
    }
    if buffer == 0 {
        return Err(unsupported(API, Kernel32Case::NullBuffer));
    }
    if let Err(reply) = abi::write_c_string(ctx.process(), ctx.env(), Va::new(buffer), &full.bytes).or_raise(at)? {
        return Ok(reply);
    }
    if file_part != 0
        && let Err(reply) = ctx.write_or_raise(Va::new(file_part), &part_address(buffer, full.part, 1)?.to_le_bytes())?
    {
        return Ok(reply);
    }
    Ok(Reply::Return(length))
}

/// # 契約
/// - 拒む: 32766 単位を超える名前なら `Unsupported`
/// - 後: NULL と [`full_units`] の拒む名前は 0 と ERROR_INVALID_NAME (何も書かない)。入れ物に収まれば完全な名前と終わりの 0 を書いて名前の長さを返す。収まらなければ (大きさが 0 でなければ終わりの 0 だけを書いて) 終わりの 0 を含めた長さを返す。`file_part` には最後の部分の番地 (無いか収まらなければ NULL)。最後のエラーは変えない @test(sake::guests fullpathw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32, u32, u32, u32)) -> Result<Reply, End>)]
fn get_full_path_name_w(ctx: &mut Ctx<'_, '_, Kernel32>, (name, size, buffer, file_part): (u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "GetFullPathNameW";
    let at = ctx.at();
    if name == 0 {
        return ctx.fail(WinError::INVALID_NAME, 0);
    }
    let text = match abi::read_wide(ctx.process(), ctx.env(), Va::new(name), MOST_UNITS.saturating_add(1)).or_fault()? {
        Ok(Some(text)) => text.into_units(),
        Ok(None) => return Err(unsupported(API, Kernel32Case::NameOverMaxPath)),
        Err(fault) => return Ok(Reply::Raise(access_violation(at.eip, fault))),
    };
    let Some(full) = full_units(&text, &ctx.dll().current_dir) else {
        return ctx.fail(WinError::INVALID_NAME, 0);
    };
    let length = u32::try_from(full.bytes.len()).map_err(|_| state("完全な名前の長さ"))?;
    let fits = length < size;
    if size != 0 {
        let shown = if fits { full.bytes.as_slice() } else { &[] };
        if let Err(reply) = ctx.write_or_raise(Va::new(buffer), &terminated(shown))? {
            return Ok(reply);
        }
    }
    if file_part != 0 {
        let part = if fits { part_address(buffer, full.part, 2)? } else { 0 };
        if let Err(reply) = ctx.write_or_raise(Va::new(file_part), &part.to_le_bytes())? {
            return Ok(reply);
        }
    }
    Ok(Reply::Return(if fits { length } else { length.saturating_add(1) }))
}

#[cfg(kani)]
mod proofs;
