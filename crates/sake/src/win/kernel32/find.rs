//! ファイルの検索 (kernel32 の `FindFirstFileA`・`FindFirstFileW`・`FindFirstFileExA`・`FindFirstFileExW`・`FindNextFileA`・`FindNextFileW`・`FindClose`)。
//!
//! 全て Windows 実機 (guest/findfile.golden) で測った規則:
//! - 名前の最後の部分は型紙 (`*`・`?` を NT の型紙にした DOS の決まり。[`crate::win::kernel32::path::matches`])。根でない
//!   ディレクトリは `.`・`..` が先、その後は NTFS の名前の順 (大文字にして比べる)。名前は置かれた綴りのまま。
//! - 見つかれば WIN32_FIND_DATAA を書いて検索のハンドルを返し、最後のエラーは変えない。属性はファイルが
//!   FILE_ATTRIBUTE_ARCHIVE (FILE_ATTRIBUTE_TEMPORARY で作ったものはそれも)、ディレクトリ (`.`・`..` も) が FILE_ATTRIBUTE_DIRECTORY (sake の記憶域は属性を持たない。
//!   GetFileAttributesA と同じ)。8.3 の別名は空 (CI の実機は 8.3 の名前を作らない)。dwReserved0 は実機が決まった値を
//!   書かないので 0。三つの時刻は [`crate::svc::stamps`] が
//!   実行の間だけ覚えるもの (実機で作ったばかりのファイルの時刻は今から 1 分の内で、作った時刻が書いた時刻と触った時刻より後でない)。
//! - 失敗は INVALID_HANDLE_VALUE で何も書かない: 無いファイル・合うものが無い型紙は ERROR_FILE_NOT_FOUND、無い
//!   ディレクトリは ERROR_PATH_NOT_FOUND、空の名前は ERROR_PATH_NOT_FOUND、区切りで終わる名前は ERROR_INVALID_PARAMETER。
//! - FindNextFileA は次を書いて TRUE (最後のエラーは変えない)、終わりは何も書かずに FALSE と ERROR_NO_MORE_FILES (何度でも)。
//! - FindClose は TRUE (最後のエラーは変えない)、閉じたハンドルをもう一度閉じると FALSE と ERROR_NOACCESS。
//!
//! W 版 (guest/findfilew.golden) は名前が UTF-16 の他は同じで、ANSI のコードページに無い文字の名前もそのまま返す。検索の
//! ハンドルは A 版と W 版で同じもので、名前は返すときに頼まれた形にする。W 版は予約の二つの欄に触れない。
//!
//! 名前と別名は 0 までを書き、その後ろのバイトには触れない (guest/findex.golden の touched)。
//!
//! 測っていない使い方 (ファイルの中を探す道筋、閉じたハンドルの
//! FindNextFileA、検索のハンドルでない値) は `Unsupported`。


/// ディレクトリ `dir` の中の名前 `entry` の、畳んだ道筋 (開いているファイルの表と属性の鍵)。
///
/// # 契約
/// - 後: `dir` の部分に `entry` を足して畳んだ道筋 @test(sake::guests tmpattr::the_default_host_matches_windows)
///
/// 篩型で絞らない: 名前はどの長さでも (足して畳むだけ)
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
use crate::win::kernel32::look::marks_of_name;
use sake_save::Save;
use sake_num::{Absent, Clamped, OrAbsent as _};
use crate::win::args::{Flags, Number};
use crate::win::cases::Kernel32Case;
use crate::win::abi::{self, Guest};
use crate::win::handles::Handle;
use sake_ordered::BTreeMap;
use std::collections::VecDeque;

use crate::win::api::{Api, FALSE, TRUE, api, unsupported};
use crate::win::error::{INVALID_HANDLE_VALUE, WinError};
use crate::win::kernel32::folders::{Chars, directory_bits, file_bits, read_name, read_name_units};
use crate::win::kernel32::names::name_page;
use crate::win::kernel32::path::{PathError, encode_name, matches, ntfs_order, search, search_units};
use crate::run::CodePage;
use crate::text::Wtf8;
use crate::win::Reply;
use crate::end::End;
use crate::guest::Va;
use crate::host::{FoldedPath, HostPath, ListedKind, StorageError};
use crate::svc::stamps::Stamp;
use crate::win::ctx::Ctx;
use crate::win::kernel32::Kernel32;
use crate::win::kernel32::stat::file_time;

/// ファイルの検索の関数。
pub static APIS: [Api; 7] = [
    api!(Kernel32, "FindFirstFileA", portable find_first_file_a),
    api!(Kernel32, "FindFirstFileW", portable find_first_file_w),
    api!(Kernel32, "FindFirstFileExA", find_first_file_ex_a),
    api!(Kernel32, "FindFirstFileExW", portable find_first_file_ex_w),
    api!(Kernel32, "FindNextFileA", portable find_next_file_a),
    api!(Kernel32, "FindNextFileW", portable find_next_file_w),
    api!(Kernel32, "FindClose", portable find_close),
];

/// WIN32_FIND_DATA の名前の位置 (属性・三つの時刻・長さ・予約の後)。
const NAMES_AT: u32 = 44;
/// WIN32_FIND_DATAA・WIN32_FIND_DATAW の cFileName の文字の数 (終わりの 0 を含む)。
const NAME_LEN: usize = 260;
/// WIN32_FIND_DATAA の cAlternateFileName の位置。
const ALTERNATE_AT_A: u32 = NAMES_AT + 260;
/// WIN32_FIND_DATAW の cAlternateFileName の位置。
const ALTERNATE_AT_W: u32 = NAMES_AT + 2 * 260;
/// 検索のハンドルの最初の値と間隔 (カーネルのハンドルと GDI のハンドルの範囲の外)。
const FIRST_HANDLE: u32 = 0x00F0_0000;
const HANDLE_STEP: u32 = 8;

/// 見つけた一つ。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
struct Found {
    /// 記憶域の名前 (置かれた綴り)。
    #[save(1)]
    name: Wtf8,
    /// 属性。
    #[save(2)]
    attributes: u32,
    /// 長さ。
    #[save(3)]
    len: u64,
    /// 時刻。
    #[save(4)]
    stamp: Stamp,
}

/// 検索のハンドルの表。
#[derive(Debug, Save)]
pub struct Finds {
    /// 開いている検索の、まだ返していないもの。
    #[save(1)]
    open: BTreeMap<u32, VecDeque<Found>>,
    /// 次に渡すハンドル。
    #[save(2)]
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
const fn given(handle: u32, next: u32) -> bool {
    FIRST_HANDLE <= handle && handle < next && handle.wrapping_sub(FIRST_HANDLE).is_multiple_of(HANDLE_STEP)
}

/// 0 で終わる名前 (cFileName に書くバイト) と、空の別名 (cAlternateFileName に書くバイト)。
///
/// # 契約
/// - 拒む: ANSI のコードページに無い名前 (A 版)、欄に収まらない名前は扱わない
/// - 後: 名前を頼まれた形にして 0 の 1 文字を足したバイト列と、0 の 1 文字。どちらの欄の残りにも Windows は触れない (guest/findex.golden の touched) @test(sake::guests findex::the_default_host_matches_windows)
///
/// 篩型で絞らない: 名前はどの長さでも (写すだけ)
fn name_fields(name: &Wtf8, chars: Chars, code_page: CodePage) -> Result<(Vec<u8>, &'static [u8]), Kernel32Case> {
    let (mut bytes, end): (Vec<u8>, &'static [u8]) = match chars {
        Chars::Ansi => (encode_name(name, code_page).map_err(|_| Kernel32Case::NameNotAnsi)?, &[0]),
        Chars::Wide => (crate::guest::le_bytes(&name.to_units()), &[0, 0]),
    };
    if bytes.len() >= NAME_LEN.saturating_mul(end.len()) {
        return Err(Kernel32Case::NameTooLong);
    }
    bytes.extend_from_slice(end);
    Ok((bytes, end))
}

/// 見つけた一つを WIN32_FIND_DATAA か WIN32_FIND_DATAW にして `out` へ書く。
///
/// # 契約
/// - 拒む: [`name_fields`] の拒む名前、書けない出力先は `api` の `Unsupported`
/// - 後: 属性、作った・触れた・書いた時刻、長さ、予約 (A は 0、W は触れない)、0 で終わる名前と空の別名を書いた。名前と別名の後ろには触れない @test(sake::guests findfile::the_default_host_matches_windows) @test(sake::guests findfilew::the_default_host_matches_windows) @test(sake::guests findex::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, Chars, u32, &Found) -> Result<(), End>)]
fn write_found(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, chars: Chars, out: u32, found: &Found) -> Result<(), End> {
    let (name, alternate) = name_fields(&found.name, chars, ctx.core().code_page).map_err(|case| unsupported(api, case))?;
    let [low, high] = [found.len & 0xFFFF_FFFF, found.len >> 32].map(u32::clamped);
    let mut bytes = Vec::with_capacity(name.len().saturating_add(4 + 24 + 16));
    bytes.extend_from_slice(&found.attributes.to_le_bytes());
    for time in [found.stamp.created, found.stamp.accessed, found.stamp.written] {
        bytes.extend_from_slice(&time.to_le_bytes());
    }
    for word in [high, low] {
        bytes.extend_from_slice(&word.to_le_bytes());
    }
    let names_at = out.wrapping_add(NAMES_AT);
    let (parts, alternate_at) = match chars {
        Chars::Ansi => {
            bytes.extend_from_slice(&[0; 8]);
            bytes.extend_from_slice(&name);
            (vec![(out, bytes)], ALTERNATE_AT_A)
        }
        Chars::Wide => (vec![(out, bytes), (names_at, name)], ALTERNATE_AT_W),
    };
    for (at, part) in parts.into_iter().chain([(out.wrapping_add(alternate_at), alternate.to_vec())]) {
        if abi::write_bytes(ctx.process(), ctx.env(), Va::new(at), &part).or_fault()?.is_err() {
            return Err(unsupported(api, Kernel32Case::UnwritableOut));
        }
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
#[must_use]
pub const fn dot_entries(root: bool) -> usize {
    if root { 0 } else { 2 }
}

/// # 契約
/// - 拒む: 名前の誤りは `Fail`。NULL と長すぎる名前、ファイルの中を探す道筋は `Unsupported`。記憶域の他の失敗は `End::Host`
/// - 後: 合うものの並び (空もある。根のディレクトリには `.`・`..` が無い @test(sake::guests rootfind::the_default_host_matches_windows))。無いディレクトリは ERROR_PATH_NOT_FOUND の `Err(Ok(..))` @test(sake::guests findfile::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 名前を読む途中か記憶域で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, Chars, u32) -> Result<Result<Vec<Found>, Result<WinError, Reply>>, End>)]
fn matching(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, chars: Chars, name: u32) -> Result<Result<Vec<Found>, Result<WinError, Reply>>, End> {
    let at = ctx.at();
    let wanted = match chars {
        Chars::Ansi => match read_name(ctx.process(), ctx.env(), at, api, name)? {
            Ok(text) => search(&text, name_page(ctx), &ctx.dll().current_dir),
            Err(reply) => return Ok(Err(Err(reply))),
        },
        Chars::Wide => match read_name_units(ctx, api, name)? {
            Ok(text) => search_units(text.units(), &ctx.dll().current_dir),
            Err(reply) => return Ok(Err(Err(reply))),
        },
    };
    let wanted = match wanted {
        Ok(wanted) => wanted,
        Err(PathError::Guest(error)) => return Ok(Err(Ok(error))),
        Err(PathError::Unsupported(case)) => return Err(unsupported(api, case)),
    };
    let mut listed = match ctx.env().host.list(&wanted.dir) {
        Ok(listed) => listed,
        Err(StorageError::NotFound | StorageError::PathNotFound) => return Ok(Err(Ok(WinError::PATH_NOT_FOUND))),
        Err(StorageError::NotDirectory) => return Err(unsupported(api, Kernel32Case::SearchPathInFile)),
        Err(error @ (StorageError::AccessDenied | StorageError::IsDirectory | StorageError::AlreadyExists | StorageError::NotEmpty | StorageError::Failed)) => return Err(End::Host(error)),
    };
    listed.sort_by_cached_key(|entry| ntfs_order(&entry.name));
    let dots = [".", ".."].map(|dot| (Wtf8::from(dot), ListedKind::Directory));
    // 根のディレクトリには `.` と `..` が無い (Windows 実機 guest/rootfind.golden: `.\*.*`・`*.*`・`C:\*.*`・`\*.*`
    // のどれも、C:\Windows\*.* と違って一つも返さない)。
    let now = file_time(ctx);
    let mut found = Vec::new();
    let mut all = Vec::with_capacity(listed.len().saturating_add(2));
    all.extend(dots.into_iter().take(dot_entries(wanted.dir.parts().is_empty())));
    all.extend(listed.into_iter().map(|entry| (entry.name, entry.kind)));
    for (entry, kind) in all {
        if !matches(&wanted.pattern, &entry) {
            continue;
        }
        let path = marked_path(&wanted.dir, &entry);
        let marks = marks_of_name(ctx, &path);
        let stamp = ctx.parts().1.files.stamp(&path, now);
        // 組の名前の一覧の情報は、その名前で最後に触れたときのもの (guest/linkshare.golden の list closed)。
        let listed = ctx.core().files.listed(&path);
        let marks = listed.map(|listed| listed.marks).absent(Absent::Omitted, marks);
        let stamp = listed.and_then(|listed| listed.stamp).absent(Absent::Declined, stamp);
        let (attributes, len) = match kind {
            ListedKind::File { len } => (file_bits(marks), listed.map(|listed| listed.len).absent(Absent::Omitted, len)),
            ListedKind::Directory => (directory_bits(marks), 0),
        };
        found.push(Found { name: entry, attributes, len, stamp });
    }
    Ok(Ok(found))
}

/// FindFirstFileA・FindFirstFileW の手順。
///
/// # 契約
/// - 拒む: `matching` と `write_found` の拒むもの、ハンドルが尽きれば `Unsupported`
/// - 後: 合うものがあれば最初を書いて検索のハンドルを返す (最後のエラーは変えない)。無ければ何も書かずに INVALID_HANDLE_VALUE と ERROR_FILE_NOT_FOUND、名前の誤りと無いディレクトリはそのエラー @test(sake::guests findfile::the_default_host_matches_windows) @test(sake::guests findfilew::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最初を書く途中で止まる。ハンドルは書けた後で渡す
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, Chars, u32, u32) -> Result<Reply, End>)]
fn find_first(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, chars: Chars, name: u32, data: u32) -> Result<Reply, End> {
    let mut found: VecDeque<Found> = match matching(ctx, api, chars, name)? {
        Ok(found) => found.into(),
        Err(Ok(error)) => return ctx.fail(error, INVALID_HANDLE_VALUE),
        Err(Err(reply)) => return Ok(reply),
    };
    let Some(first) = found.pop_front() else {
        return ctx.fail(WinError::FILE_NOT_FOUND, INVALID_HANDLE_VALUE);
    };
    let handle = ctx.dll().finds.next;
    let next = handle.checked_add(HANDLE_STEP).ok_or(unsupported(api, Kernel32Case::ExhaustedFindHandle))?;
    write_found(ctx, api, chars, data, &first)?;
    ctx.dll_mut().finds.next = next;
    ctx.dll_mut().finds.open.insert(handle, found);
    Ok(Reply::Return(handle))
}

/// FindNextFileA・FindNextFileW の手順。
///
/// # 契約
/// - 拒む: 開いている検索のハンドルでない値と `write_found` の拒むものは `Unsupported`
/// - 後: 残りがあれば次を書いて TRUE (最後のエラーは変えない)、無ければ何も書かずに FALSE と ERROR_NO_MORE_FILES @test(sake::guests findfile::the_default_host_matches_windows) @test(sake::guests findfilew::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 次を取り出した後で書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, Chars, u32, u32) -> Result<Reply, End>)]
fn find_next(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, chars: Chars, handle: u32, data: u32) -> Result<Reply, End> {
    let Some(rest) = ctx.dll_mut().finds.open.get_mut(&handle) else {
        return Err(unsupported(api, Kernel32Case::NotOpenFindHandle));
    };
    let Some(next) = rest.pop_front() else {
        return ctx.fail(WinError::NO_MORE_FILES, FALSE);
    };
    write_found(ctx, api, chars, data, &next)?;
    Ok(Reply::Return(TRUE))
}

/// # 契約
/// - 拒む: [`find_first`] と同じ
/// - 後: ANSI の名前の [`find_first`] @test(sake::guests findfile::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`find_first`] と同じ
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Va, Va)) -> Result<Reply, End>)]
fn find_first_file_a(ctx: &mut Ctx<'_, '_, Kernel32>, (name, data): (Va, Va)) -> Result<Reply, End> {
    find_first(ctx, "FindFirstFileA", Chars::Ansi, name.get(), data.get())
}

/// # 契約
/// - 拒む: [`find_first`] と同じ
/// - 後: UTF-16 の名前の [`find_first`] @test(sake::guests findfilew::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`find_first`] と同じ
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Va, Va)) -> Result<Reply, End>)]
fn find_first_file_w(ctx: &mut Ctx<'_, '_, Kernel32>, (name, data): (Va, Va)) -> Result<Reply, End> {
    find_first(ctx, "FindFirstFileW", Chars::Wide, name.get(), data.get())
}

/// FindFirstFileExA・FindFirstFileExW の、返す面・探し方・絞り込み・旗の扱い。
///
/// # 契約
/// - 拒む: 絞り込みがあるか、測っていない探し方 (0・1 の他) と旗 (0・FIND_FIRST_EX_LARGE_FETCH の他) は `FindExOptions`
/// - 後: 返す面が FindExInfoStandard (0) か FindExInfoBasic (1) なら真、他は偽 (ERROR_INVALID_PARAMETER) @test(sake::guests findex::the_default_host_matches_windows) @kani(find_ex_levels)
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
const fn ex_level(level: u32, search: u32, filter: u32, flags: u32) -> Result<bool, Kernel32Case> {
    match (search, filter, flags) {
        (0 | 1, 0, 0 | 2) => Ok(level < 2),
        _ => Err(Kernel32Case::FindExOptions),
    }
}

/// FindFirstFileExA・FindFirstFileExW の手順。sake の別名はいつも空なので、別名を尋ねない FindExInfoBasic も同じ中身になる。
///
/// # 契約
/// - 拒む: [`ex_level`] と [`find_first`] の拒むもの
/// - 後: 知っている面なら [`find_first`] と同じ (探し方と旗では変わらない)、他は ERROR_INVALID_PARAMETER で INVALID_HANDLE_VALUE @test(sake::guests findex::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`find_first`] と同じ
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, Chars, (Va, Number, Va, Number, Va, Flags)) -> Result<Reply, End>)]
fn find_first_ex(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, chars: Chars, (name, level, data, search, filter, flags): (Va, Number, Va, Number, Va, Flags)) -> Result<Reply, End> {
    if ex_level(level.0, search.0, filter.get(), flags.0).map_err(|case| unsupported(api, case))? {
        find_first(ctx, api, chars, name.get(), data.get())
    } else {
        ctx.fail(WinError::INVALID_PARAMETER, INVALID_HANDLE_VALUE)
    }
}

/// # 契約
/// - 拒む: [`find_first_ex`] と同じ
/// - 後: ANSI の名前の [`find_first_ex`] @test(sake::guests findex::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`find_first_ex`] と同じ
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Va, Number, Va, Number, Va, Flags)) -> Result<Reply, End>)]
fn find_first_file_ex_a(ctx: &mut Ctx<'_, '_, Kernel32>, args: (Va, Number, Va, Number, Va, Flags)) -> Result<Reply, End> {
    find_first_ex(ctx, "FindFirstFileExA", Chars::Ansi, args)
}

/// # 契約
/// - 拒む: [`find_first_ex`] と同じ
/// - 後: UTF-16 の名前の [`find_first_ex`] @test(sake::guests findex::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`find_first_ex`] と同じ
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Va, Number, Va, Number, Va, Flags)) -> Result<Reply, End>)]
fn find_first_file_ex_w(ctx: &mut Ctx<'_, '_, Kernel32>, args: (Va, Number, Va, Number, Va, Flags)) -> Result<Reply, End> {
    find_first_ex(ctx, "FindFirstFileExW", Chars::Wide, args)
}

/// # 契約
/// - 拒む: [`find_next`] と同じ
/// - 後: ANSI の名前の [`find_next`] @test(sake::guests findfile::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`find_next`] と同じ
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Handle, Va)) -> Result<Reply, End>)]
fn find_next_file_a(ctx: &mut Ctx<'_, '_, Kernel32>, (handle, data): (Handle, Va)) -> Result<Reply, End> {
    find_next(ctx, "FindNextFileA", Chars::Ansi, handle.0, data.get())
}

/// # 契約
/// - 拒む: [`find_next`] と同じ
/// - 後: UTF-16 の名前の [`find_next`] @test(sake::guests findfilew::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`find_next`] と同じ
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Handle, Va)) -> Result<Reply, End>)]
fn find_next_file_w(ctx: &mut Ctx<'_, '_, Kernel32>, (handle, data): (Handle, Va)) -> Result<Reply, End> {
    find_next(ctx, "FindNextFileW", Chars::Wide, handle.0, data.get())
}

/// # 契約
/// - 拒む: 渡したことのない値は `Unsupported`
/// - 後: 開いている検索なら閉じて TRUE (最後のエラーは変えない)。閉じたハンドルは FALSE と ERROR_NOACCESS、INVALID_HANDLE_VALUE は FALSE と ERROR_INVALID_HANDLE @test(sake::guests findfile::the_default_host_matches_windows) @test(sake::guests chgnotif::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Handle,)) -> Result<Reply, End>)]
fn find_close(ctx: &mut Ctx<'_, '_, Kernel32>, (handle,): (Handle,)) -> Result<Reply, End> {
    if handle.0 == INVALID_HANDLE_VALUE {
        return ctx.fail(WinError::INVALID_HANDLE, FALSE);
    }
    if ctx.dll_mut().finds.open.remove(&handle.0).is_some() {
        return Ok(Reply::Return(TRUE));
    }
    if ctx.dll().finds.closed(handle.0) {
        return ctx.fail(WinError::CLOSED_FIND, FALSE);
    }
    Err(unsupported("FindClose", Kernel32Case::UnknownValue))
}
