//! ファイルの検索 (kernel32 の `FindFirstFileA`・`FindNextFileA`・`FindClose`)。
//!
//! 全て Windows 実機 (guest/findfile.golden) で測った規則:
//! - 名前の最後の部分は型紙 (`*`・`?` を NT の型紙にした DOS の決まり。[`crate::win::kernel32::path::matches`])。根でない
//!   ディレクトリは `.`・`..` が先、その後は NTFS の名前の順 (大文字にして比べる)。名前は置かれた綴りのまま。
//! - 見つかれば WIN32_FIND_DATAA を書いて検索のハンドルを返し、最後のエラーは変えない。属性はファイルが
//!   FILE_ATTRIBUTE_ARCHIVE (FILE_ATTRIBUTE_TEMPORARY で作ったものはそれも)、ディレクトリ (`.`・`..` も) が FILE_ATTRIBUTE_DIRECTORY (sake の記憶域は属性を持たない。
//!   GetFileAttributesA と同じ)。8.3 の別名は空 (CI の実機は 8.3 の名前を作らない)。dwReserved0 は実機が決まった値を
//!   書かないので 0。三つの時刻は、sake の記憶域が時刻を持たないので今の時刻 (実機で作ったばかりのファイルの時刻は
//!   今から 1 分の内で、作った時刻が書いた時刻と触った時刻より後でない)。
//! - 失敗は INVALID_HANDLE_VALUE で何も書かない: 無いファイル・合うものが無い型紙は ERROR_FILE_NOT_FOUND、無い
//!   ディレクトリは ERROR_PATH_NOT_FOUND、空の名前は ERROR_PATH_NOT_FOUND、区切りで終わる名前は ERROR_INVALID_PARAMETER。
//! - FindNextFileA は次を書いて TRUE (最後のエラーは変えない)、終わりは何も書かずに FALSE と ERROR_NO_MORE_FILES (何度でも)。
//! - FindClose は TRUE (最後のエラーは変えない)、閉じたハンドルをもう一度閉じると FALSE と ERROR_NOACCESS。
//!
//! 測っていない使い方 (ファイルの中を探す道筋、閉じたハンドルの
//! FindNextFileA、検索のハンドルでない値) は `Unsupported`。


/// ディレクトリ `dir` の中の名前 `entry` の、畳んだ道筋 (開いているファイルの表と属性の鍵)。
///
/// # 契約
/// - 後: `dir` の部分に `entry` を足して畳んだ道筋 @test(sake::guests tmpattr::the_default_host_matches_windows)
///
/// 篩型で絞らない: 名前はどの長さでも (足して畳むだけ)
#[flux_rs::spec(fn(&HostPath, &Wtf8) -> FoldedPath)]
fn entry_path(dir: &HostPath, entry: &Wtf8) -> FoldedPath {
    let mut parts = dir.parts().to_vec();
    parts.push(entry.clone());
    HostPath::new(parts).folded()
}

/// 見つけた名前 `entry` の属性を覚えている道筋 (`.` はディレクトリ `dir` そのもの、`..` はその親)。
///
/// # 契約
/// - 後: `.` なら `dir`、`..` なら `dir` の親 (根なら根)、他は [`entry_path`] (どれも大文字と小文字の違いを除いた形) @test(sake::guests fileattr::the_default_host_matches_windows)
fn marked_path(dir: &HostPath, entry: &Wtf8) -> FoldedPath {
    let mut parts = dir.parts().to_vec();
    if *entry == Wtf8::from(".") {
        return HostPath::new(parts).folded();
    }
    if *entry == Wtf8::from("..") {
        parts.pop();
        return HostPath::new(parts).folded();
    }
    entry_path(dir, entry)
}

#[cfg(kani)]
mod proofs;
use crate::win::cases::Kernel32Case;
use crate::win::abi::{self, Guest};
use std::collections::{BTreeMap, VecDeque};

use crate::win::api::{Api, FALSE, TRUE, api, unsupported};
use crate::win::error::{INVALID_HANDLE_VALUE, WinError};
use crate::win::kernel32::folders::{directory_bits, file_bits, read_name};
use crate::win::kernel32::path::{PathError, encode_name, matches, ntfs_order, search};
use crate::text::Wtf8;
use crate::win::Reply;
use crate::end::End;
use crate::guest::Va;
use crate::host::{FoldedPath, HostPath, ListedKind, StorageError};
use crate::win::ctx::Ctx;
use crate::win::kernel32::Kernel32;

/// ファイルの検索の関数。
pub static APIS: [Api; 3] = [
    api!(Kernel32, "FindFirstFileA", find_first_file_a),
    api!(Kernel32, "FindNextFileA", find_next_file_a),
    api!(Kernel32, "FindClose", find_close),
];

/// WIN32_FIND_DATAA の cFileName の長さ (終わりの 0 を含む)。
const NAME_LEN: usize = 260;
/// WIN32_FIND_DATAA の cAlternateFileName の長さ。
const ALTERNATE_LEN: usize = 14;
/// 検索のハンドルの最初の値と間隔 (カーネルのハンドルと GDI のハンドルの範囲の外)。
const FIRST_HANDLE: u32 = 0x00F0_0000;
const HANDLE_STEP: u32 = 8;

/// 見つけた一つ。
#[derive(Clone, Debug, PartialEq, Eq)]
struct Found {
    /// ANSI の名前 (終わりの 0 を含めない)。
    name: Vec<u8>,
    /// 属性。
    attributes: u32,
    /// 長さ。
    len: u64,
}

/// 検索のハンドルの表。
#[derive(Debug)]
pub struct Finds {
    /// 開いている検索の、まだ返していないもの。
    open: BTreeMap<u32, VecDeque<Found>>,
    /// 次に渡すハンドル。
    next: u32,
}

impl Default for Finds {
    fn default() -> Finds {
        Finds { open: BTreeMap::new(), next: FIRST_HANDLE }
    }
}

impl Finds {
    /// `handle` が前に渡して閉じたハンドルか。
    ///
    /// # 契約
    /// - 後: 渡したハンドルの範囲と間隔にあり、開いていなければ真 @test(sake::guests findfile::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 手はどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(&Self, u32) -> bool)]
    fn closed(&self, handle: u32) -> bool {
        given(handle, self.next) && !self.open.contains_key(&handle)
    }
}

/// `handle` が、次に渡す番号が `next` の表の、前に渡した検索のハンドルか。
///
/// # 契約
/// - 後: 最初の番号から `next` の前までの、間隔に合う番号だけ真。INVALID_HANDLE_VALUE は渡さないので偽 @kani(find_handles_given) @test(sake::guests findfile::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (比べるだけ)
#[flux_rs::spec(fn(u32, u32) -> bool)]
const fn given(handle: u32, next: u32) -> bool {
    FIRST_HANDLE <= handle && handle < next && handle.wrapping_sub(FIRST_HANDLE).is_multiple_of(HANDLE_STEP)
}

/// 見つけた一つを WIN32_FIND_DATAA にして `out` へ書く。
///
/// # 契約
/// - 拒む: 長すぎる名前、書けない出力先は `api` の `Unsupported`
/// - 後: 属性、三つの時刻 (どれも `now`)、長さ、0 の予約、0 で埋めた名前と空の別名の 318 バイトを書いた @test(sake::guests findfile::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, u32, &Found, u64) -> Result<(), End>)]
fn write_found(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, out: u32, found: &Found, now: u64) -> Result<(), End> {
    if found.name.len() >= NAME_LEN {
        return Err(unsupported(api, Kernel32Case::NameTooLong));
    }
    let [low, high] = [found.len & 0xFFFF_FFFF, found.len >> 32].map(|half| u32::try_from(half).unwrap_or(u32::MAX));
    let mut bytes = Vec::with_capacity(4 + 24 + 16 + NAME_LEN + ALTERNATE_LEN);
    bytes.extend_from_slice(&found.attributes.to_le_bytes());
    for _ in 0..3 {
        bytes.extend_from_slice(&now.to_le_bytes());
    }
    for word in [high, low, 0, 0] {
        bytes.extend_from_slice(&word.to_le_bytes());
    }
    bytes.extend_from_slice(&found.name);
    bytes.resize(bytes.len().saturating_add(NAME_LEN.saturating_sub(found.name.len())).saturating_add(ALTERNATE_LEN), 0);
    if abi::write_bytes(ctx.process(), ctx.env(), Va::new(out), &bytes).or_fault()?.is_err() {
        return Err(unsupported(api, Kernel32Case::UnwritableOut));
    }
    Ok(())
}

/// 探すディレクトリの中で型紙に合うもの (根でなければ `.`・`..` を先に、後は NTFS の名前の順)。
///
/// 一覧の先頭に置く `.` と `..` の数。
///
/// # 契約
/// - 後: 根のディレクトリは 0 (Windows 実機 guest/rootfind.golden)、他は 2 (guest/findfile.golden) @test(sake::guests rootfind::the_default_host_matches_windows) @kani(find_dot_entries)
///
/// 篩型で絞らない: 整数を受け取らない
#[flux_rs::spec(fn(bool) -> usize)]
#[must_use]
pub const fn dot_entries(root: bool) -> usize {
    if root { 0 } else { 2 }
}

/// # 契約
/// - 拒む: 名前の誤りは `Fail`。ファイルの中を探す道筋、ANSI にできない名前は `Unsupported`。記憶域の他の失敗は `End::Host`
/// - 後: 合うものの並び (空もある。根のディレクトリには `.`・`..` が無い @test(sake::guests rootfind::the_default_host_matches_windows))。無いディレクトリは ERROR_PATH_NOT_FOUND の `Err(Ok(..))` @test(sake::guests findfile::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 名前を読む途中か記憶域で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, u32) -> Result<Result<Vec<Found>, Result<WinError, Reply>>, End>)]
fn matching(ctx: &mut Ctx<'_, '_, Kernel32>, name: u32) -> Result<Result<Vec<Found>, Result<WinError, Reply>>, End> {
    let at = ctx.at();
    const API: &str = "FindFirstFileA";
    let text = match read_name(ctx.process(), ctx.env(), at, API, name)? {
        Ok(text) => text,
        Err(reply) => return Ok(Err(Err(reply))),
    };
    let wanted = match search(&text, ctx.core().code_page, &ctx.dll().current_dir) {
        Ok(wanted) => wanted,
        Err(PathError::Guest(error)) => return Ok(Err(Ok(error))),
        Err(PathError::Unsupported(case)) => return Err(unsupported(API, case)),
    };
    let mut listed = match ctx.env().host.list(&wanted.dir) {
        Ok(listed) => listed,
        Err(StorageError::NotFound | StorageError::PathNotFound) => return Ok(Err(Ok(WinError::PATH_NOT_FOUND))),
        Err(StorageError::NotDirectory) => return Err(unsupported(API, Kernel32Case::SearchPathInFile)),
        Err(error @ (StorageError::AccessDenied | StorageError::IsDirectory | StorageError::AlreadyExists | StorageError::NotEmpty | StorageError::Failed)) => return Err(End::Host(error)),
    };
    listed.sort_by_cached_key(|entry| ntfs_order(&entry.name));
    let dots = [".", ".."].map(|dot| (Wtf8::from(dot), ListedKind::Directory));
    // 根のディレクトリには `.` と `..` が無い (Windows 実機 guest/rootfind.golden: `.\*.*`・`*.*`・`C:\*.*`・`\*.*`
    // のどれも、C:\Windows\*.* と違って一つも返さない)。
    let mut found = Vec::new();
    let mut all = Vec::with_capacity(listed.len().saturating_add(2));
    all.extend(dots.into_iter().take(dot_entries(wanted.dir.parts().is_empty())));
    all.extend(listed.into_iter().map(|entry| (entry.name, entry.kind)));
    for (entry, kind) in all {
        if !matches(&wanted.pattern, &entry) {
            continue;
        }
        let name = encode_name(&entry, ctx.core().code_page).map_err(|_| unsupported(API, Kernel32Case::NameNotAnsi))?;
        let marks = ctx.core().files.marks(&marked_path(&wanted.dir, &entry));
        let (attributes, len) = match kind {
            ListedKind::File { len } => (file_bits(marks), len),
            ListedKind::Directory => (directory_bits(marks), 0),
        };
        found.push(Found { name, attributes, len });
    }
    Ok(Ok(found))
}

/// # 契約
/// - 拒む: `matching` の拒むもの、書けない出力先、ハンドルが尽きれば `Unsupported`
/// - 後: 合うものがあれば最初を書いて検索のハンドルを返す (最後のエラーは変えない)。無ければ何も書かずに INVALID_HANDLE_VALUE と ERROR_FILE_NOT_FOUND、名前の誤りと無いディレクトリはそのエラー @test(sake::guests findfile::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最初を書く途中で止まる。ハンドルは書けた後で渡す
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32, u32)) -> Result<Reply, End>)]
fn find_first_file_a(ctx: &mut Ctx<'_, '_, Kernel32>, (name, data): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "FindFirstFileA";
    let mut found: VecDeque<Found> = match matching(ctx, name)? {
        Ok(found) => found.into(),
        Err(Ok(error)) => return ctx.fail(error, INVALID_HANDLE_VALUE),
        Err(Err(reply)) => return Ok(reply),
    };
    let Some(first) = found.pop_front() else {
        return ctx.fail(WinError::FILE_NOT_FOUND, INVALID_HANDLE_VALUE);
    };
    let handle = ctx.dll().finds.next;
    let next = handle.checked_add(HANDLE_STEP).ok_or(unsupported(API, Kernel32Case::ExhaustedFindHandle))?;
    let now = ctx.env().host.wall().utc;
    write_found(ctx, API, data, &first, now)?;
    ctx.dll_mut().finds.next = next;
    ctx.dll_mut().finds.open.insert(handle, found);
    Ok(Reply::Return(handle))
}

/// # 契約
/// - 拒む: 開いている検索のハンドルでない値、書けない出力先は `Unsupported`
/// - 後: 残りがあれば次を書いて TRUE (最後のエラーは変えない)、無ければ何も書かずに FALSE と ERROR_NO_MORE_FILES @test(sake::guests findfile::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 次を取り出した後で書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32, u32)) -> Result<Reply, End>)]
fn find_next_file_a(ctx: &mut Ctx<'_, '_, Kernel32>, (handle, data): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "FindNextFileA";
    let Some(rest) = ctx.dll_mut().finds.open.get_mut(&handle) else {
        return Err(unsupported(API, Kernel32Case::NotOpenFindHandle));
    };
    let Some(next) = rest.pop_front() else {
        return ctx.fail(WinError::NO_MORE_FILES, FALSE);
    };
    let now = ctx.env().host.wall().utc;
    write_found(ctx, API, data, &next, now)?;
    Ok(Reply::Return(TRUE))
}

/// # 契約
/// - 拒む: 渡したことのない値は `Unsupported`
/// - 後: 開いている検索なら閉じて TRUE (最後のエラーは変えない)。閉じたハンドルは FALSE と ERROR_NOACCESS、INVALID_HANDLE_VALUE は FALSE と ERROR_INVALID_HANDLE @test(sake::guests findfile::the_default_host_matches_windows) @test(sake::guests chgnotif::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32,)) -> Result<Reply, End>)]
fn find_close(ctx: &mut Ctx<'_, '_, Kernel32>, (handle,): (u32,)) -> Result<Reply, End> {
    if handle == INVALID_HANDLE_VALUE {
        return ctx.fail(WinError::INVALID_HANDLE, FALSE);
    }
    if ctx.dll_mut().finds.open.remove(&handle).is_some() {
        return Ok(Reply::Return(TRUE));
    }
    if ctx.dll().finds.closed(handle) {
        return ctx.fail(WinError::CLOSED_FIND, FALSE);
    }
    Err(unsupported("FindClose", Kernel32Case::UnknownValue))
}
