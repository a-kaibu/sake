//! ファイルの版の情報 (version の `GetFileVersionInfoSizeA`・`GetFileVersionInfoA`・`VerQueryValueA`)。
//!
//! 全て Windows 実機 (guest/krkrpaths.golden) で測った。版の情報は実行ファイルの VERSIONINFO の資源
//! (`VS_VERSIONINFO` の木)。実行ファイル自身のものはイメージから、他のファイルのものは全体を読んで取り出す (otherfile.rs)。
//! - GetFileVersionInfoSizeA: 資源の長さ len の 2 倍 + 4 を返し、ハンドルの出力に 0 を書いて最後のエラーを 0 にする。
//!   無いファイルは 0 を返し、ハンドルの出力に 0、最後のエラーは ERROR_FILE_NOT_FOUND。
//! - GetFileVersionInfoA: 入れ物の先頭へ資源をそのまま写し、len の位置へ印 "FE2X" を書いて残りは触らない。
//!   最後のエラーは 0。資源より小さい入れ物は何も書かずに FALSE と ERROR_INSUFFICIENT_BUFFER。
//! - VerQueryValueA: 道筋の名前を `\` で区切り、子の名前を大文字と小文字を区別せずに辿る。二進の値は木の中の値の位置と
//!   wValueLength (バイト)、文字の値は ANSI にした写しを len + 4 + (木の中の値の位置) へ書いてその位置と wValueLength
//!   (終わりの 0 を含む文字数) を返す。成功は最後のエラーを 0、無い名前は FALSE と ERROR_RESOURCE_TYPE_NOT_FOUND で
//!   長さの出力に 0 を書き、値の出力は触らない。

#[cfg(kani)]
mod proofs;

use kome::IoId;

use crate::win::ctx::Capacity;
use crate::win::args::{Reserved};
use crate::win::cases::VersionCase;
use crate::win::abi::{self, Guest};
use crate::win::api::{Api, FALSE, TRUE, api, unsupported};
use crate::win::error::WinError;
use crate::win::kernel32::folders::{Chars, Named, read_name};
use crate::win::ctx::Ctx;
use crate::win::version::{Version, VersionRead};
use crate::win::{Answered, Pending, Reply, Whole};
use crate::end::End;
use crate::guest::Va;
use crate::host::HostPath;
use crate::svc::files::FileKey;
use crate::win::kernel32::file::{Started, Unstarted, Writers, read_whole};
use crate::text::Wtf8;

/// 何も書かずに失敗すると Windows で測った入れ物の大きさ (GetFileVersionInfoA、guest/krkrpaths.golden の small)。
const MEASURED_SMALL: u32 = 64;

/// ファイルの版の情報の関数。
pub static APIS: [Api; 6] = [
    api!(Version, "GetFileVersionInfoSizeA", typed get_file_version_info_size_a),
    api!(Version, "GetFileVersionInfoSizeW", typed get_file_version_info_size_w),
    api!(Version, "GetFileVersionInfoA", typed get_file_version_info_a),
    api!(Version, "GetFileVersionInfoW", typed get_file_version_info_w),
    api!(Version, "VerQueryValueA", typed ver_query_value_a),
    api!(Version, "VerQueryValueW", typed ver_query_value_w),
];

/// 版の情報の資源の種類 (RT_VERSION)。
pub(super) const RT_VERSION: u16 = 16;
/// GetFileVersionInfoA が資源の後ろに書く印。
const SIGNATURE: [u8; 4] = *b"FE2X";
/// 木の節の見出し (wLength・wValueLength・wType) のバイト数。
const HEADER: usize = 6;
/// 文字の値の節の wType。
const TEXT: u16 = 1;

/// 版の情報を求めたファイル。
enum Target {
    /// 実行ファイル自身: 資源の長さとその中身。
    Own(Vec<u8>),
    /// 他のファイル: 全体の読み込みを出した。
    Reading(IoId, FileKey),
    /// ゲストへ返すエラー。
    Fail(WinError),
    /// 名前を読めなかったときの access violation の答え。
    Raise(Reply),
}

/// 名前 `name` (`chars` の文字) のファイルの版の情報の資源。
///
/// # 契約
/// - 拒む: 誤りのある名前、途中の無い道筋、版の情報が一つの言語の一つでない実行ファイル、壊れた資源は `api` の `Unsupported`
/// - 後: 実行ファイル自身 (大文字と小文字を区別しない) なら資源の中身、無いファイルは ERROR_FILE_NOT_FOUND、資源の無い実行ファイル自身は資源の無い PE のエラー (guest/oncefolderx.golden の version.size) の `Fail`、他のファイルは全体の読み込みを出して `Reading` @test(sake::guests krkrpaths::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 名前と資源を読む途中で止まる (ゲストのメモリは読むだけ)
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Version>, &str, u32, Chars) -> Result<Target, End>)]
fn target(ctx: &mut Ctx<'_, '_, Version>, api: &'static str, name: u32, chars: Chars) -> Result<Target, End> {
    let path = match super::needs::read_path(ctx, api, name, chars)? {
        Named::Path(path) => path,
        Named::Fail(_) => return Err(unsupported(api, VersionCase::InvalidName)),
        Named::Raise(reply) => return Ok(Target::Raise(reply)),
    };
    if path.folded() != HostPath::new(vec![Wtf8::from(super::needs::exe_file_name(ctx))]).folded() {
        return match read_whole(ctx, &path, Writers::Allowed)? {
            Ok(Started::Missing) => Ok(Target::Fail(WinError::FILE_NOT_FOUND)),
            Ok(Started::Reading(io, file)) => Ok(Target::Reading(io, file)),
            Ok(Started::Empty) => Ok(Target::Fail(super::otherfile::EMPTY)),
            Err(Unstarted::NoDirectory | Unstarted::Unopenable | Unstarted::Shared | Unstarted::TooLarge | Unstarted::NoResources) => Err(unsupported(api, VersionCase::UnopenableFile)),
        };
    }
    // 実行ファイルの基底はいつもモジュールなので、資源が引けないのは資源のディレクトリが無いときだけ。
    let Ok(Some(resources)) = ctx.core().resources_of(ctx.core().image_base) else { return Ok(Target::Fail(super::otherfile::NO_RESOURCES)) };
    let data = resources.only(RT_VERSION).ok_or(unsupported(api, VersionCase::NotOneLanguage))?;
    if data.size > u32::from(u16::MAX) {
        return Err(unsupported(api, VersionCase::VersionInfoTooLarge));
    }
    let mut bytes = vec![0u8; crate::guest::host_len(data.size)];
    let from = Va::new(ctx.core().image_base.wrapping_add(data.rva));
    if abi::read_into(ctx.process(), ctx.env(), from, &mut bytes).or_fault()?.is_err() {
        return Err(unsupported(api, VersionCase::UnreadableVersionInfo));
    }
    checked(api, bytes).map(Target::Own)
}

/// 版の情報の資源 `bytes` の長さを確かめる。
#[flux_rs::spec(fn(&str, Vec<u8>) -> Result<Vec<u8>, End>)]
pub(super) fn checked(api: &'static str, bytes: Vec<u8>) -> Result<Vec<u8>, End> {
    if bytes.len() > usize::from(u16::MAX) {
        return Err(unsupported(api, VersionCase::VersionInfoTooLarge));
    }
    if node_len(&bytes) != Some(bytes.len()) {
        return Err(unsupported(api, VersionCase::VersionSizeMismatch));
    }
    Ok(bytes)
}

/// 資源の長さ `len` の版の情報の入れ物の大きさ (写しと印と ANSI の写しの場所)。
///
/// # 契約
/// - 後: `len` の 2 倍 + 4 (len が 65535 以下ならあふれない) @test(sake::guests krkrpaths::the_default_host_matches_windows) @kani(version_full_size)
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(u32) -> u32)]
const fn full_size(len: u32) -> u32 {
    len.saturating_mul(2).saturating_add(4)
}

/// 版の情報の問い合わせ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Query {
    /// 大きさ (GetFileVersionInfoSizeA・W)。
    Size,
    /// 中身 (GetFileVersionInfoA・W)。
    Info {
        /// 名前の文字。
        chars: Chars,
        /// 入れ物の大きさ。
        size: u32,
        /// 入れ物。
        data: u32,
    },
}

/// 見つけたファイル `found` で問い合わせに答えるか、読み込みを待つ。
///
/// # 契約
/// - 拒む: [`answer`] の拒むものなら `End`
/// - 後: 中身かエラーが決まっていれば [`answer`] の戻り値と最後のエラー。読み込みを出していれば問い合わせを覚えてスレッドを止め、
///   読み終えたら [`super::otherfile::settled`] で答える @test(sake::guests krkrpaths::the_default_host_matches_windows) @test(sake::guests verother::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 入れ物か最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: 整数を受け取らず返さない
#[flux_rs::spec(fn(&mut Ctx<Version>, &str, Target, Query) -> Result<Reply, End>)]
fn finish(ctx: &mut Ctx<'_, '_, Version>, api: &'static str, found: Target, query: Query) -> Result<Reply, End> {
    let info = match found {
        Target::Own(bytes) => Ok(bytes),
        Target::Fail(error) => Err(error),
        Target::Raise(reply) => return Ok(reply),
        Target::Reading(io, file) => {
            ctx.dll_mut().reads.insert(io, VersionRead { api, query });
            return Ok(Reply::Block(Pending::Whole { io, file, reader: Whole::VersionInfo, answer: None }));
        }
    };
    let Answered { value, error } = answer(ctx, api, info, query)?;
    ctx.fail(error, value)
}

/// 版の情報の資源か見つからない理由 `info` で、問い合わせに答える。
///
/// # 契約
/// - 拒む: 資源より大きく全ての大きさと違う入れ物、64 バイトより大きく資源より小さい入れ物と W 版の資源より小さい入れ物 (縮め方を測っていない)、書けない入れ物は `Unsupported`
/// - 後: 理由があれば 0 とそのエラーで、入れ物に触らない。大きさは資源の長さの 2 倍 + 4 と 0。中身は、入れ物が全ての大きさなら資源を写して後ろに "FE2X" を書き TRUE と 0、A 版の 64 バイト以下の入れ物は何も書かずに FALSE と ERROR_INSUFFICIENT_BUFFER @test(sake::guests krkrpaths::the_default_host_matches_windows) @test(sake::guests verinfow::the_default_host_matches_windows) @test(sake::guests verother::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 入れ物を書く途中で止まる
///
/// 篩型で絞らない: 整数を受け取らず返さない
#[flux_rs::spec(fn(&mut Ctx<Version>, &str, Result<Vec<u8>, WinError>, Query) -> Result<Answered, End>)]
pub(super) fn answer(ctx: &mut Ctx<'_, '_, Version>, api: &'static str, info: Result<Vec<u8>, WinError>, query: Query) -> Result<Answered, End> {
    let mut bytes = match info {
        Ok(bytes) => bytes,
        Err(error) => return Ok(Answered { value: 0, error }),
    };
    let Query::Info { chars, size, data } = query else {
        return Ok(Answered { value: full_size(u32::try_from(bytes.len()).unwrap_or(u32::MAX)), error: WinError::SUCCESS });
    };
    let len = u32::try_from(bytes.len()).unwrap_or(u32::MAX);
    if size < len {
        // 64 バイトの入れ物への GetFileVersionInfoA は何も書かずに失敗する (guest/krkrpaths.golden の small) が、
        // 資源の長さ - 1 の入れ物への GetFileVersionInfoW は成功して木を縮める (Windows 実機 808、docs/measured/version.md)。
        // 縮め方の規則は測りきっていないので、測った 64 バイト以下の A 版の他は止める。
        if measured_short(chars == Chars::Ansi, size) {
            return Ok(Answered { value: FALSE, error: WinError::INSUFFICIENT_BUFFER });
        }
        return Err(unsupported(api, VersionCase::TruncatingBuffer));
    }
    if size != full_size(len) {
        return Err(unsupported(api, VersionCase::BufferSizeMismatch));
    }
    bytes.extend_from_slice(&SIGNATURE);
    if abi::write_bytes(ctx.process(), ctx.env(), Va::new(data), &bytes).or_fault()?.is_err() {
        return Err(unsupported(api, VersionCase::UnwritableBuffer));
    }
    Ok(Answered { value: TRUE, error: WinError::SUCCESS })
}

/// GetFileVersionInfoSizeA・W (`chars` の名前) の答え。
///
/// # 契約
/// - 拒む: `target` の拒むファイル、NULL でない書けないハンドルの出力は `Unsupported`
/// - 後: ハンドルの出力が NULL でなければ 0 を書き、実行ファイル自身なら資源の長さの 2 倍 + 4 を返して最後のエラーを 0、無いファイルは 0 と ERROR_FILE_NOT_FOUND (A 版と W 版で同じ答え) @test(sake::guests krkrpaths::the_default_host_matches_windows) @test(sake::guests verw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ハンドルを書いた後で最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Version>, &str, Chars, u32, u32) -> Result<Reply, End>)]
fn version_size(ctx: &mut Ctx<'_, '_, Version>, api: &'static str, chars: Chars, name: u32, handle: u32) -> Result<Reply, End> {
    let found = target(ctx, api, name, chars)?;
    if let Target::Raise(reply) = found {
        return Ok(reply);
    }
    // NULL のハンドルの出力は書かずに同じ答え (guest/krkrpaths.golden の null_handle.*、guest/verw.golden の own_null)。
    if handle != 0 && abi::write_u32(ctx.process(), ctx.env(), Va::new(handle), 0).or_fault()?.is_err() {
        return Err(unsupported(api, VersionCase::UnwritableHandleOut));
    }
    finish(ctx, api, found, Query::Size)
}

/// # 契約
/// - 拒む: [`version_size`] の拒むもの
/// - 後: [`version_size`] の ANSI の名前の答え @test(sake::guests krkrpaths::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`version_size`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Version>, (Va, Va)) -> Result<Reply, End>)]
fn get_file_version_info_size_a(ctx: &mut Ctx<'_, '_, Version>, (name, handle): (Va, Va)) -> Result<Reply, End> {
    version_size(ctx, "GetFileVersionInfoSizeA", Chars::Ansi, name.get(), handle.get())
}

/// # 契約
/// - 拒む: [`version_size`] の拒むもの
/// - 後: [`version_size`] の UTF-16 の名前の答え @test(sake::guests verw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`version_size`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Version>, (Va, Va)) -> Result<Reply, End>)]
fn get_file_version_info_size_w(ctx: &mut Ctx<'_, '_, Version>, (name, handle): (Va, Va)) -> Result<Reply, End> {
    version_size(ctx, "GetFileVersionInfoSizeW", Chars::Wide, name.get(), handle.get())
}

/// GetFileVersionInfoA・W (`chars` の名前) の答え。
///
/// # 契約
/// - 拒む: `target` の拒むファイル、[`answer`] の拒む入れ物は `Unsupported`
/// - 後: 資源の無いファイルと無いファイルは FALSE とそのエラー。入れ物が全ての大きさなら資源を写して後ろに "FE2X" を書き、TRUE と最後のエラー 0 (A 版と W 版で同じ答え)。A 版の 64 バイト以下の入れ物は何も書かずに FALSE と ERROR_INSUFFICIENT_BUFFER @test(sake::guests krkrpaths::the_default_host_matches_windows) @test(sake::guests verinfow::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 写した後で最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Version>, &str, Chars, u32, u32, u32) -> Result<Reply, End>)]
fn version_info(ctx: &mut Ctx<'_, '_, Version>, api: &'static str, chars: Chars, name: u32, size: u32, data: u32) -> Result<Reply, End> {
    let found = target(ctx, api, name, chars)?;
    finish(ctx, api, found, Query::Info { chars, size, data })
}

/// # 契約
/// - 拒む: [`version_info`] の拒むもの
/// - 後: [`version_info`] の ANSI の名前の答え @test(sake::guests krkrpaths::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`version_info`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Version>, (Va, Reserved, Capacity, Va)) -> Result<Reply, End>)]
fn get_file_version_info_a(ctx: &mut Ctx<'_, '_, Version>, (name, _handle, size, data): (Va, Reserved, Capacity, Va)) -> Result<Reply, End> {
    version_info(ctx, "GetFileVersionInfoA", Chars::Ansi, name.get(), size.0, data.get())
}

/// # 契約
/// - 拒む: [`version_info`] の拒むもの
/// - 後: [`version_info`] の UTF-16 の名前の答え @test(sake::guests verinfow::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`version_info`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Version>, (Va, Reserved, Capacity, Va)) -> Result<Reply, End>)]
fn get_file_version_info_w(ctx: &mut Ctx<'_, '_, Version>, (name, _handle, size, data): (Va, Reserved, Capacity, Va)) -> Result<Reply, End> {
    version_info(ctx, "GetFileVersionInfoW", Chars::Wide, name.get(), size.0, data.get())
}

/// 版の情報の木の中で見つけた値。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Value {
    /// 木の先頭からの値の位置。
    at: usize,
    /// wValueLength (二進はバイト数、文字は終わりの 0 を含む文字数)。
    len: u16,
    /// 文字の値か。
    text: bool,
}

/// 木の根の節の wLength。
///
/// # 契約
/// - 拒む: 見出しが `tree` の外なら `None`
/// - 後: 根の節の wLength @test(the_measured_tree_answers_the_measured_queries)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
#[flux_rs::spec(fn(&[u8]) -> Option<usize>)]
fn node_len(tree: &[u8]) -> Option<usize> {
    u16_at(tree, 0).map(usize::from)
}

/// 位置 `at` の u16。
///
/// # 契約
/// - 拒む: `tree` の外なら `None`
/// - 後: 位置 `at` からの 2 バイトの小さい方を先にした値 @test(the_measured_tree_answers_the_measured_queries)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
#[flux_rs::spec(fn(&[u8], usize) -> Option<u16>)]
fn u16_at(tree: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes([*tree.get(at)?, *tree.get(at.checked_add(1)?)?]))
}

/// 4 の倍数へ切り上げる。
///
/// # 契約
/// - 拒む: あふれれば `None`
/// - 後: `at` 以上の最小の 4 の倍数 @test(the_measured_tree_answers_the_measured_queries)
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(usize) -> Option<usize>)]
fn align4(at: usize) -> Option<usize> {
    Some(at.checked_add(3)? & !3)
}

/// 位置 `at` の節の、名前 (UTF-16)、値、子の始まりと終わり。
struct Node {
    key: Vec<u16>,
    value: Value,
    children: usize,
    end: usize,
}

/// 位置 `at` の節を読む。
///
/// # 契約
/// - 拒む: 見出し・名前・値・節が `tree` の外か `limit` の外なら `None`
/// - 後: 名前、値の位置と長さ、子の始まり (値の後を 4 の倍数へ) と節の終わり @test(the_measured_tree_answers_the_measured_queries)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
#[flux_rs::spec(fn(&[u8], usize, usize) -> Option<Node>)]
fn node(tree: &[u8], at: usize, limit: usize) -> Option<Node> {
    let len = usize::from(u16_at(tree, at)?);
    let value_len = u16_at(tree, at.checked_add(2)?)?;
    let text = u16_at(tree, at.checked_add(4)?)? == TEXT;
    let end = at.checked_add(len)?;
    if len < HEADER || end > limit {
        return None;
    }
    let mut cursor = at.checked_add(HEADER)?;
    let mut key = Vec::new();
    loop {
        let unit = u16_at(tree, cursor)?;
        cursor = cursor.checked_add(2)?;
        if unit == 0 {
            break;
        }
        key.push(unit);
    }
    let value_at = align4(cursor)?;
    let bytes = if text { usize::from(value_len).checked_mul(2)? } else { usize::from(value_len) };
    let value_end = value_at.checked_add(bytes)?;
    if value_end > end {
        return None;
    }
    let children = align4(value_end)?.min(end);
    Some(Node { key, value: Value { at: value_at, len: value_len, text }, children, end })
}

/// 版の情報の木 `tree` の道筋 `path` (`\` で区切った ASCII の名前の列) の値。
///
/// # 契約
/// - 拒む: 名前の無い道筋、壊れた木は `Err(())`
/// - 後: 根から、各々の名前と大文字と小文字を区別せずに等しい最初の子を辿った節の値。無ければ `Ok(None)` @test(the_measured_tree_answers_the_measured_queries)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
#[flux_rs::spec(fn(&[u8], &[u8]) -> Result<Option<Value>, ()>)]
fn find(tree: &[u8], path: &[u8]) -> Result<Option<Value>, ()> {
    let mut current = node(tree, 0, tree.len()).ok_or(())?;
    for part in path.split(|byte| *byte == b'\\') {
        if part.is_empty() {
            continue;
        }
        let mut cursor = current.children;
        let mut next = None;
        while cursor < current.end {
            let child = node(tree, cursor, current.end).ok_or(())?;
            let same = child.key.len() == part.len()
                && child.key.iter().zip(part).all(|(unit, byte)| u8::try_from(*unit).is_ok_and(|unit| unit.eq_ignore_ascii_case(byte)));
            cursor = align4(child.end).ok_or(())?;
            if same {
                next = Some(child);
                break;
            }
        }
        match next {
            Some(child) => current = child,
            None => return Ok(None),
        }
    }
    Ok(Some(current.value))
}

/// 道筋 `path` を辿ると、名前を根の子の名前と比べるか。
///
/// # 契約
/// - 後: 根に子があり、道筋に空でない名前があれば真 @test(sake::guests krkrpaths::the_default_host_matches_windows) @test(sake::guests oncefolderq::the_default_host_matches_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読むだけ)
#[flux_rs::spec(fn(&[u8], &[u8]) -> bool)]
fn compares(tree: &[u8], path: &[u8]) -> bool {
    node(tree, 0, tree.len()).is_some_and(|root| root.children < root.end) && path.iter().any(|byte| *byte != b'\\')
}

/// 道筋の名前の上限 (終わりの 0 を含めない)。
const SUB_LIMIT: usize = 259;

/// 資源より小さい入れ物が、Windows で測った何も書かずに失敗する入れ物か (64 バイト以下の A 版の入れ物)。
///
/// # 契約
/// - 後: A 版で 64 バイト以下なら真 (guest/krkrpaths.golden の small)、他は偽 (縮め方を測っていないので止める) @test(sake::guests krkrpaths::the_default_host_matches_windows) @kani(version_wide_answers)
///
/// 篩型で絞らない: 大きさはどの値でも (比べるだけ)
#[flux_rs::spec(fn(bool, u32) -> bool)]
#[must_use]
pub const fn measured_short(ansi: bool, size: u32) -> bool {
    ansi && size <= MEASURED_SMALL
}

/// UTF-16 の道筋の一文字が ASCII ならそのバイト。
///
/// # 契約
/// - 拒む: 0x80 以上の文字は `None`
/// - 後: 0x7F 以下の文字はその下位のバイト @test(sake::guests verinfow::the_default_host_matches_windows) @kani(version_wide_answers)
///
/// 篩型で絞らない: 文字はどの値でも (比べるだけ)
#[flux_rs::spec(fn(u16) -> Option<u8>)]
#[must_use]
pub const fn ascii_unit(unit: u16) -> Option<u8> {
    let [low, high] = unit.to_le_bytes();
    if high == 0 && low.is_ascii() { Some(low) } else { None }
}

/// VerQueryValueW の道筋 (UTF-16) を読み、ASCII だけならそのバイトの列にする。
///
/// # 契約
/// - 拒む: NULL の道筋、上限より長いか ASCII でない道筋は `Unsupported`
/// - 後: 読めればバイトの列、読めなければ access violation の答え @test(sake::guests verinfow::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りるだけで何も変えない
///
/// 篩型で絞らない: 番地はどの値でも (読むだけ)
#[flux_rs::spec(fn(&mut Ctx<Version>, &str, u32) -> Result<Result<Vec<u8>, Reply>, End>)]
fn read_wide_sub(ctx: &mut Ctx<'_, '_, Version>, api: &'static str, sub: u32) -> Result<Result<Vec<u8>, Reply>, End> {
    let at = ctx.at();
    if sub == 0 {
        return Err(unsupported(api, crate::win::cases::Kernel32Case::NullName));
    }
    let path = match abi::read_wide(ctx.process(), ctx.env(), Va::new(sub), SUB_LIMIT.saturating_add(1)).or_fault()? {
        Ok(Some(path)) => path,
        Ok(None) => return Err(unsupported(api, VersionCase::LongOrNonAsciiPath)),
        Err(fault) => return Ok(Err(Reply::Raise(crate::win::access_violation(at.eip, fault)))),
    };
    path.units().iter().map(|unit| ascii_unit(*unit)).collect::<Option<Vec<u8>>>().map(Ok).ok_or(unsupported(api, VersionCase::LongOrNonAsciiPath))
}

/// VerQueryValueA・W (`chars` の道筋と文字の値) の答え。
///
/// # 契約
/// - 拒む: NULL の入れ物か道筋、ASCII でない道筋、"FE2X" の印の無い入れ物の文字の値 (A 版)、壊れた木、空か ASCII でない文字の値 (A 版)、読めないか書けない場所は `Unsupported`
/// - 後: 見つかれば値の位置 (A 版の文字の値は ANSI の写しを書いたその位置、W 版は木の中の UTF-16 の値の位置) と wValueLength を書いて TRUE と最後のエラー 0。無ければ長さの出力に 0 を書いて FALSE と ERROR_RESOURCE_TYPE_NOT_FOUND @test(sake::guests krkrpaths::the_default_host_matches_windows) @test(sake::guests verinfow::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 写しと出力を書いた後で最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Version>, &str, Chars, (u32, u32), (u32, u32)) -> Result<Reply, End>)]
fn query_value(ctx: &mut Ctx<'_, '_, Version>, api: &'static str, chars: Chars, (block, sub): (u32, u32), (value, len): (u32, u32)) -> Result<Reply, End> {
    let at = ctx.at();
    if block == 0 {
        return Err(unsupported(api, VersionCase::NullBuffer));
    }
    let read = match chars {
        Chars::Ansi => read_name(ctx.process(), ctx.env(), at, api, sub)?,
        Chars::Wide => read_wide_sub(ctx, api, sub)?,
    };
    let path = match read {
        Ok(path) => path,
        Err(reply) => return Ok(reply),
    };
    if path.len() > SUB_LIMIT || !path.is_ascii() {
        return Err(unsupported(api, VersionCase::LongOrNonAsciiPath));
    }
    let mut head = [0u8; 2];
    if abi::read_into(ctx.process(), ctx.env(), Va::new(block), &mut head).or_fault()?.is_err() {
        return Err(unsupported(api, VersionCase::UnreadableBuffer));
    }
    let tree_len = usize::from(u16::from_le_bytes(head));
    let mut tree = vec![0u8; tree_len];
    if abi::read_into(ctx.process(), ctx.env(), Va::new(block), &mut tree).or_fault()?.is_err() {
        return Err(unsupported(api, VersionCase::UnreadableBuffer));
    }
    if compares(&tree, &path) {
        super::needs::names_compared(ctx);
    }
    let Some(found) = find(&tree, &path).map_err(|()| unsupported(api, VersionCase::BrokenVersionInfo))? else {
        if abi::write_u32(ctx.process(), ctx.env(), Va::new(len), 0).or_fault()?.is_err() {
            return Err(unsupported(api, VersionCase::UnwritableLengthOut));
        }
        return ctx.fail(WinError::RESOURCE_TYPE_NOT_FOUND, FALSE);
    };
    let offset = if found.text && chars == Chars::Ansi {
        let mut mark = [0u8; SIGNATURE.len()];
        let end = u32::try_from(tree_len).map_err(|_| unsupported(api, VersionCase::ValuePosition))?;
        if abi::read_into(ctx.process(), ctx.env(), Va::new(block.wrapping_add(end)), &mut mark).or_fault()?.is_err() || mark != SIGNATURE {
            return Err(unsupported(api, VersionCase::BufferWithoutFe2x));
        }
        let ansi = ansi_text(&tree, found).ok_or(unsupported(api, VersionCase::EmptyOrNonAsciiValue))?;
        let copy = found.at.checked_add(tree_len).and_then(|at| at.checked_add(SIGNATURE.len())).ok_or(unsupported(api, VersionCase::ValuePosition))?;
        let copy = u32::try_from(copy).map_err(|_| unsupported(api, VersionCase::ValuePosition))?;
        if abi::write_bytes(ctx.process(), ctx.env(), Va::new(block.wrapping_add(copy)), &ansi).or_fault()?.is_err() {
            return Err(unsupported(api, VersionCase::UnwritableBuffer));
        }
        copy
    } else {
        u32::try_from(found.at).map_err(|_| unsupported(api, VersionCase::ValuePosition))?
    };
    if abi::write_u32(ctx.process(), ctx.env(), Va::new(value), block.wrapping_add(offset)).or_fault()?.is_err() {
        return Err(unsupported(api, VersionCase::UnwritableValueOut));
    }
    if abi::write_u32(ctx.process(), ctx.env(), Va::new(len), u32::from(found.len)).or_fault()?.is_err() {
        return Err(unsupported(api, VersionCase::UnwritableLengthOut));
    }
    ctx.set_last_error(WinError::SUCCESS)?;
    Ok(Reply::Return(TRUE))
}

/// # 契約
/// - 拒む: [`query_value`] の拒むもの
/// - 後: [`query_value`] の ANSI の答え @test(sake::guests krkrpaths::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`query_value`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Version>, (Va, Va, Va, Va)) -> Result<Reply, End>)]
fn ver_query_value_a(ctx: &mut Ctx<'_, '_, Version>, (block, sub, value, len): (Va, Va, Va, Va)) -> Result<Reply, End> {
    query_value(ctx, "VerQueryValueA", Chars::Ansi, (block.get(), sub.get()), (value.get(), len.get()))
}

/// # 契約
/// - 拒む: [`query_value`] の拒むもの
/// - 後: [`query_value`] の UTF-16 の答え @test(sake::guests verinfow::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`query_value`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Version>, (Va, Va, Va, Va)) -> Result<Reply, End>)]
fn ver_query_value_w(ctx: &mut Ctx<'_, '_, Version>, (block, sub, value, len): (Va, Va, Va, Va)) -> Result<Reply, End> {
    query_value(ctx, "VerQueryValueW", Chars::Wide, (block.get(), sub.get()), (value.get(), len.get()))
}

/// 文字の値 `found` の ANSI の写し (ASCII だけの値はどのコードページでも同じバイト)。
///
/// # 契約
/// - 前: `found` は `tree` の文字の値 @caller
/// - 拒む: 空、ASCII でない文字、終わりの 0 で終わらない値は `None`
/// - 後: 各々の文字の下位のバイト (終わりの 0 を含む) @test(the_measured_tree_answers_the_measured_queries)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
#[flux_rs::spec(fn(&[u8], Value) -> Option<Vec<u8>>)]
fn ansi_text(tree: &[u8], found: Value) -> Option<Vec<u8>> {
    let units = usize::from(found.len);
    let bytes = tree.get(found.at..found.at.checked_add(units.checked_mul(2)?)?)?;
    let text: Vec<u8> = bytes.as_chunks::<2>().0.iter().map(|pair| u16::from_le_bytes(*pair)).map(u8::try_from).collect::<Result<_, _>>().ok()?;
    match text.split_last() {
        Some((&0, rest)) if rest.iter().all(|byte| *byte != 0 && byte.is_ascii()) => Some(text),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// guest/krkrpaths.golden の GetFileVersionInfoA の資源の部分 (bytes.* の行を len まで)。
    fn measured_tree() -> Vec<u8> {
        let golden = include_str!("../../../../../guest/krkrpaths.golden");
        let mut bytes = Vec::new();
        for line in golden.lines() {
            let Some(line) = line.trim_end().strip_prefix("bytes.") else { continue };
            let hex = line.split(' ').nth(1).unwrap_or_default();
            for pair in hex.as_bytes().chunks(2) {
                let digits = core::str::from_utf8(pair).unwrap_or_default();
                bytes.push(u8::from_str_radix(digits, 16).unwrap_or(0));
            }
        }
        let len = node_len(&bytes).unwrap_or(0);
        bytes.truncate(len);
        bytes
    }

    #[test]
    fn the_measured_tree_answers_the_measured_queries() {
        let tree = measured_tree();
        assert_eq!(tree.len(), 0x138);
        assert_eq!(find(&tree, b"\\"), Ok(Some(Value { at: 0x28, len: 0x34, text: false })));
        assert_eq!(find(&tree, b"\\VarFileInfo\\Translation"), Ok(Some(Value { at: 0x134, len: 4, text: false })));
        let version = find(&tree, b"\\StringFileInfo\\041104b0\\FileVersion");
        assert_eq!(version, Ok(Some(Value { at: 0xb8, len: 8, text: true })));
        assert_eq!(version.ok().flatten().and_then(|found| ansi_text(&tree, found)), Some(b"1.2.3.4\0".to_vec()));
        assert_eq!(0xb8 + 0x138 + 4, 0x1f4);
        assert_eq!(find(&tree, b"\\StringFileInfo\\041104b0\\Missing"), Ok(None));
        assert_eq!(full_size(0x138), 0x274);
        assert_eq!(align4(5), Some(8));
    }
}
