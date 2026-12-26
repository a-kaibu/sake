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

use sake_save::Save;
use sake_version_core::answers::{ascii_unit, full_size, measured_short};
use sake_version_core::tree::{ansi_text, compares, find, node_len};
use kome::IoId;
use sake_num::Clamped;

use sake::win::ctx::Capacity;
use sake::win::args::{Reserved};
use crate::version::cases::VersionCase;
use sake::win::env::abi::{self, Guest};
use sake::win::api::{Api, Dll, FALSE, TRUE, api, unsupported};
use sake::win::error::WinError;
use sake::win::kernel32::folders::{Chars, Named, read_name};
use sake::win::ctx::Ctx;
use crate::version::{TABLES, Version, VersionRead};
use sake::win::leaf::called;
use sake::win::{Answered, Pending, Reply, Whole};
use sake::end::End;
use sake::guest::Va;
use sake::host::HostPath;
use sake::svc::files::FileKey;
use sake::win::kernel32::file::{Started, Unstarted, Writers, read_whole};
use sake::text::Wtf8;
use sake::win::kernel32::language::{self, Form, language_name};

/// ファイルの版の情報の関数。
pub static APIS: [Api; 8] = [
    api!(Version, "VerLanguageNameA", ver_language_name_a),
    api!(Version, "VerLanguageNameW", ver_language_name_w),
    api!(Version, "GetFileVersionInfoSizeA", get_file_version_info_size_a),
    api!(Version, "GetFileVersionInfoSizeW", get_file_version_info_size_w),
    api!(Version, "GetFileVersionInfoA", get_file_version_info_a),
    api!(Version, "GetFileVersionInfoW", get_file_version_info_w),
    api!(Version, "VerQueryValueA", ver_query_value_a),
    api!(Version, "VerQueryValueW", ver_query_value_w),
];

fn ver_language_name_a(ctx: &mut Ctx<'_, '_, Version>, args: language::Arguments) -> Result<Reply, End> {
    language_name(ctx, Form::Ansi("VerLanguageNameA"), args)
}

fn ver_language_name_w(ctx: &mut Ctx<'_, '_, Version>, args: language::Arguments) -> Result<Reply, End> {
    language_name(ctx, Form::Wide("VerLanguageNameW"), args)
}

/// 版の情報の資源の種類 (RT_VERSION)。
pub(super) const RT_VERSION: u16 = 16;
/// GetFileVersionInfoA が資源の後ろに書く印。
const SIGNATURE: [u8; 4] = *b"FE2X";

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
    let Some(resources) = ctx.core().own_resources() else { return Ok(Target::Fail(super::otherfile::NO_RESOURCES)) };
    let data = resources.only(RT_VERSION).ok_or(unsupported(api, VersionCase::NotOneLanguage))?;
    if data.size > u32::from(u16::MAX) {
        return Err(unsupported(api, VersionCase::VersionInfoTooLarge));
    }
    let from = ctx.core().image_base().wrapping_add(data.rva);
    let Ok(bytes) = abi::read_vec(ctx.process(), ctx.env(), from, sake::guest::host_len(data.size)).or_fault()? else {
        return Err(unsupported(api, VersionCase::UnreadableVersionInfo));
    };
    checked(api, bytes).map(Target::Own)
}

/// 版の情報の資源 `bytes` の長さを確かめる。
pub(super) fn checked(api: &'static str, bytes: Vec<u8>) -> Result<Vec<u8>, End> {
    if bytes.len() > usize::from(u16::MAX) {
        return Err(unsupported(api, VersionCase::VersionInfoTooLarge));
    }
    if node_len(&bytes) != Some(bytes.len()) {
        return Err(unsupported(api, VersionCase::VersionSizeMismatch));
    }
    Ok(bytes)
}

/// 版の情報の問い合わせ。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(super) enum Query {
    /// 大きさ (GetFileVersionInfoSizeA・W)。
    #[save(1)]
    Size,
    /// 中身 (GetFileVersionInfoA・W)。
    #[save(2)]
    Info {
        /// 名前の文字。
        #[save(1)]
        chars: Chars,
        /// 入れ物の大きさ。
        #[save(2)]
        size: u32,
        /// 入れ物。
        #[save(3)]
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
            ctx.dll_mut().reads.insert(io, VersionRead { api: called(TABLES, api)?, query });
            return Ok(Reply::Block(Pending::Whole { io, file, reader: Whole::Leaf(Dll::Version), answer: None }));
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
        return Ok(Answered { value: full_size(u32::clamped(bytes.len())), error: WinError::SUCCESS });
    };
    let len = u32::clamped(bytes.len());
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

/// 道筋の名前の上限 (終わりの 0 を含めない)。
const SUB_LIMIT: usize = 259;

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
        return Err(unsupported(api, sake::win::cases::Kernel32Case::NullName));
    }
    let path = match abi::read_wide(ctx.process(), ctx.env(), Va::new(sub), SUB_LIMIT.saturating_add(1)).or_fault()? {
        Ok(Some(path)) => path,
        Ok(None) => return Err(unsupported(api, VersionCase::LongOrNonAsciiPath)),
        Err(fault) => return Ok(Err(Reply::Raise(sake::win::access_violation(at.eip, fault)))),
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
    let Ok(tree) = abi::read_vec(ctx.process(), ctx.env(), Va::new(block), tree_len).or_fault()? else {
        return Err(unsupported(api, VersionCase::UnreadableBuffer));
    };
    if compares(&tree, &path) {
        super::needs::names_compared(ctx);
    }
    let Some(found) = find(&tree, &path).map_err(|_| unsupported(api, VersionCase::BrokenVersionInfo))? else {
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
