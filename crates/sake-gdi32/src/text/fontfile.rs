//! ファイルのフォントの登録 (gdi32 の `AddFontResourceA`・`AddFontResourceW`・`AddFontResourceExA`・
//! `AddFontResourceExW` と、外す `RemoveFontResource` の同じ 4 つ)。
//!
//! Windows 実機で測った:
//! - 無いファイルの名前は、旗が FR_PRIVATE でも 0 でも、登録は 0 で最後のエラーは ERROR_FILE_NOT_FOUND
//!   (guest/fontfile.golden の missing.private・missing.public)。外すのも 0 と ERROR_FILE_NOT_FOUND (missing.remove)。
//! - NULL の名前は登録も外すのも 0 で最後のエラーは変えない。空の名前は 0 と ERROR_INVALID_PARAMETER
//!   (guest/fontpub.golden・guest/fontpubmix.golden の null.*・empty.*)。
//! - あるファイルの登録はフォントの数 (OS/2 に cp932 のカバレッジのあるフォントは文字集合つきの面が別に数えられて 2)
//!   を返し、成功しても最後のエラーを ERROR_FILE_NOT_FOUND にする (guest/fontfilew.ja-golden の add)。ただし、プロセスで
//!   初めての旗の無い登録だけは ERROR_INSUFFICIENT_BUFFER にする (guest/fontpub.golden の made.a、
//!   guest/fontpubmix.golden の public)。登録したフォントは名前で選べる。
//! - 外すのは道筋と範囲 (旗) が同じ登録の数だけ TRUE、残りが無ければ 0 で、どちらも最後のエラーは
//!   ERROR_FILE_NOT_FOUND (guest/fontpubmix.golden の remove.*)。
//! - A 版は名前を既定の ANSI コードページから読むだけで同じ (Windows の A 版は名前を UTF-16 にして W 版に渡す)。
//!
//! 登録はファイル全体を読み終えてから答える ([`sake::win::leaf::Reads`])。

#[cfg(kani)]
mod proofs;

use sake_save::Save;
use sake::guest::Va;
use sake::win::args::{Flags, Reserved};
use kome::{IoId, IoOutcome};

use sake::end::End;
use sake::host::{FoldedPath, HostPath};
use sake::svc::files::FileKey;
use sake::win::leaf::called;
use sake::win::api::{Api, Dll, TRUE, api, unsupported};
use crate::cases::Gdi32Case;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use crate::{Gdi, TABLES};
use crate::needs::font_path;
use sake::win::kernel32::file::{Started, Unstarted, Writers, read_whole, whole_bytes};
use sake::win::kernel32::folders::Chars;
use sake::win::{Answered, Pending, Reply, Whole, state};

use super::font::{Scope, Source, face_count};

/// ファイルのフォントの関数。
pub static APIS: [Api; 8] = [
    api!(Gdi32, "AddFontResourceA", add_font_resource_a),
    api!(Gdi32, "AddFontResourceW", add_font_resource_w),
    api!(Gdi32, "RemoveFontResourceA", remove_font_resource_a),
    api!(Gdi32, "RemoveFontResourceW", remove_font_resource_w),
    api!(Gdi32, "AddFontResourceExA", add_font_resource_ex_a),
    api!(Gdi32, "AddFontResourceExW", add_font_resource_ex_w),
    api!(Gdi32, "RemoveFontResourceExA", remove_font_resource_ex_a),
    api!(Gdi32, "RemoveFontResourceExW", remove_font_resource_ex_w),
];

/// プロセスだけの登録 (FR_PRIVATE)。
const FR_PRIVATE: u32 = 0x10;

/// 読み込み中のファイルのフォントの登録。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct FontRead {
    /// 関数の名前。
    #[save(1)]
    api: &'static Api,
    /// 読んでいるファイルの道筋 (外すときに比べる)。
    #[save(2)]
    path: FoldedPath,
    /// 登録の範囲。
    #[save(3, absent = Scope::Private)]
    scope: Scope,
}

/// Windows で測った旗 (0 と FR_PRIVATE) と NULL の予約の組の範囲。他の組は `None`。
///
/// # 契約
/// - 後: 予約が NULL で、旗が 0 なら `Public`、FR_PRIVATE なら `Private` @kani(gdi_font_file_flags)
///
/// 篩型で絞らない: 旗と予約はどの値でも (比べるだけ)
const fn measured_scope(flags: u32, reserved: u32) -> Option<Scope> {
    match (flags, reserved) {
        (0, 0) => Some(Scope::Public),
        (FR_PRIVATE, 0) => Some(Scope::Private),
        _ => None,
    }
}

/// 名前の引数が NULL か空のときの答え。どちらでもなければ `None`。
///
/// # 契約
/// - 拒む: 最後のエラーを書けなければ `End`
/// - 後: NULL は 0 で最後のエラーを変えない。空の名前は 0 と ERROR_INVALID_PARAMETER。読めない名前は access violation の答え @test(sake::guests fontpub::the_default_host_matches_windows) @test(sake::guests fontpubmix::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (読むだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, Chars, u32) -> Result<Option<Reply>, End>)]
fn no_name(ctx: &mut Ctx<'_, '_, Gdi>, chars: Chars, name: u32) -> Result<Option<Reply>, End> {
    if name == 0 {
        return Ok(Some(Reply::Return(0)));
    }
    let empty = match chars {
        Chars::Ansi => ctx.read_or_raise::<[u8; 1]>(Va::new(name))?.map(|unit| unit == [0]),
        Chars::Wide => ctx.read_or_raise::<[u8; 2]>(Va::new(name))?.map(|unit| unit == [0, 0]),
    };
    match empty {
        Ok(true) => ctx.fail(WinError::INVALID_PARAMETER, 0).map(Some),
        Ok(false) => Ok(None),
        Err(reply) => Ok(Some(reply)),
    }
}

/// 登録と外すことの引数 `[名前, 旗, 予約]` を、道筋と範囲にする。
///
/// # 契約
/// - 拒む: 0 と FR_PRIVATE 以外の旗か NULL でない予約、[`font_path`] の拒む名前なら `End`
/// - 後: 道筋と範囲。NULL と空の名前は [`no_name`] の答え、読めない名前は access violation の答えを `Err` で返す @test(sake::guests fontfile::the_default_host_matches_windows) @test(sake::guests fontpubmix::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, Chars, [u32; 3]) -> Result<Result<(HostPath, Scope), Reply>, End>)]
fn named(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, chars: Chars, [name, flags, reserved]: [u32; 3]) -> Result<Result<(HostPath, Scope), Reply>, End> {
    let Some(scope) = measured_scope(flags, reserved) else {
        return Err(unsupported(api, Gdi32Case::UnmeasuredFontFileFlags));
    };
    if let Some(reply) = no_name(ctx, chars, name)? {
        return Ok(Err(reply));
    }
    Ok(font_path(ctx, api, name, chars)?.map(|path| (path, scope)))
}

/// 登録の共通: 名前の先のファイル全体の読み込みを始める。
///
/// # 契約
/// - 拒む: 0 と FR_PRIVATE 以外の旗か NULL でない予約、[`font_path`] の拒む名前、空のファイル、
///   開けない・共有できない・4 GiB を超える・読み込みを出せないファイル (どれも Windows で測っていない) なら `End`
/// - 後: NULL と空の名前は [`no_name`]。無いファイルは 0 と ERROR_FILE_NOT_FOUND (guest/fontfile.golden の missing.*)。あるファイルは読み込みを出して
///   スレッドを止め、読み終えたら [`settled`] で答える。読めない名前は access violation の答え @test(sake::guests fontfile::the_default_host_matches_windows) @test(sake::guests fontfilew_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書くかファイルを開く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, Chars, u32, u32, u32) -> Result<Reply, End>)]
fn add(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, chars: Chars, name: u32, flags: u32, reserved: u32) -> Result<Reply, End> {
    let (path, scope) = match named(ctx, api, chars, [name, flags, reserved])? {
        Ok(named) => named,
        Err(reply) => return Ok(reply),
    };
    match read_whole(ctx, &path, Writers::Allowed)? {
        Ok(Started::Missing) => ctx.fail(WinError::FILE_NOT_FOUND, 0),
        Ok(Started::Reading(io, file)) => {
            ctx.dll_mut().font_reads.insert(io, FontRead { api: called(TABLES, api)?, path: path.folded(), scope });
            Ok(Reply::Block(Pending::Whole { io, file, reader: Whole::Leaf(Dll::Gdi32), answer: None }))
        }
        Ok(Started::Empty) => Err(unsupported(api, Gdi32Case::EmptyFontFile)),
        Err(Unstarted::NoDirectory | Unstarted::Unopenable | Unstarted::Shared | Unstarted::TooLarge | Unstarted::NoResources) => Err(unsupported(api, Gdi32Case::UnopenableFontFile)),
    }
}

/// 登録のファイルの読み込みが終端した。中身をフォントとして登録し、ファイルを閉じて答えを返す。
///
/// # 契約
/// - 拒む: 覚えていない要求、表に無いファイルは `End`。失敗か取消の終端、読む途中で変わったファイル、TrueType として読めない中身
///   (Windows で測っていない) は登録の関数の `Unsupported`
/// - 後: 道筋と範囲を出どころにして登録し、フォントの数 ([`face_count`]) と ERROR_FILE_NOT_FOUND (プロセスで初めての旗の無い登録は ERROR_INSUFFICIENT_BUFFER) @test(sake::guests fontfilew_matches_japanese_windows) @test(sake::guests fontpubmix::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 要求を外した後で止まる
/// - 順序: 登録してからファイルを閉じる
///
/// 篩型で絞らない: 切れ端はどの長さでも (読むだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, IoId, FileKey, IoOutcome, &[u8]) -> Result<Answered, End>)]
pub(crate) fn settled(ctx: &mut Ctx<'_, '_, Gdi>, io: IoId, file: FileKey, outcome: IoOutcome, data: &[u8]) -> Result<Answered, End> {
    let read = ctx.dll_mut().font_reads.remove(&io).ok_or(state("登録の無いフォントのファイルの読み込み"))?;
    let expected = ctx.core().files.length(file).ok_or(state("読んでいるフォントのファイルが表に無い"))?;
    let Some(bytes) = whole_bytes(outcome, expected, data)? else { return Err(unsupported(read.api.name, Gdi32Case::FontFileReadFailed)) };
    let ttf = super::ttf::parse(bytes).ok_or(unsupported(read.api.name, Gdi32Case::UnreadableTrueTypeFont))?;
    let count = face_count(&ttf);
    ctx.dll_mut().register(Source::File(read.path, read.scope), ttf, bytes);
    let first_public = read.scope == Scope::Public && !std::mem::replace(&mut ctx.dll_mut().public_font_added, true);
    let (_, core, env) = ctx.parts();
    core.files.finish_reading(file, expected, env.host);
    let error = if first_public { WinError::INSUFFICIENT_BUFFER } else { WinError::FILE_NOT_FOUND };
    Ok(Answered { value: count, error })
}

/// 外すことの共通: 名前の道筋の登録を一つ外す。
///
/// # 契約
/// - 拒む: 0 と FR_PRIVATE 以外の旗か NULL でない予約、[`font_path`] の拒む名前なら `End`
/// - 後: NULL と空の名前は [`no_name`]。道筋と範囲の同じ登録があれば一つ外して TRUE、無ければ (無いファイルも) 0。どちらも最後のエラーは
///   ERROR_FILE_NOT_FOUND (guest/fontfile.golden の missing.remove、guest/fontpubmix.golden の remove.*)。読めない名前は access violation の答え @test(sake::guests fontfile::the_default_host_matches_windows) @test(sake::guests fontfilew_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, Chars, u32, u32, u32) -> Result<Reply, End>)]
fn remove(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, chars: Chars, name: u32, flags: u32, reserved: u32) -> Result<Reply, End> {
    let path = match named(ctx, api, chars, [name, flags, reserved])? {
        Ok((path, scope)) => Source::File(path.folded(), scope),
        Err(reply) => return Ok(reply),
    };
    let Some(at) = ctx.dll().memfonts.iter().position(|registered| registered.source == path) else {
        return ctx.fail(WinError::FILE_NOT_FOUND, 0);
    };
    ctx.dll_mut().memfonts.remove(at);
    ctx.fail(WinError::FILE_NOT_FOUND, TRUE)
}

/// `AddFontResourceExA(名前, 旗, 予約)`。
///
/// # 契約
/// - 拒む: [`add`] の拒むもの
/// - 後: [`add`] の答え (名前は既定の ANSI コードページのバイト) @test(sake::guests fontfile::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`add`] と同じ
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Va, Flags, Reserved)) -> Result<Reply, End>)]
fn add_font_resource_ex_a(ctx: &mut Ctx<'_, '_, Gdi>, (name, flags, reserved): (Va, Flags, Reserved)) -> Result<Reply, End> {
    add(ctx, "AddFontResourceExA", Chars::Ansi, name.get(), flags.0, reserved.0)
}

/// `AddFontResourceExW(名前, 旗, 予約)`。
///
/// # 契約
/// - 拒む: [`add`] の拒むもの
/// - 後: [`add`] の答え (名前は UTF-16) @test(sake::guests fontfilew_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`add`] と同じ
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Va, Flags, Reserved)) -> Result<Reply, End>)]
fn add_font_resource_ex_w(ctx: &mut Ctx<'_, '_, Gdi>, (name, flags, reserved): (Va, Flags, Reserved)) -> Result<Reply, End> {
    add(ctx, "AddFontResourceExW", Chars::Wide, name.get(), flags.0, reserved.0)
}

/// `RemoveFontResourceExA(名前, 旗, 予約)`。
///
/// # 契約
/// - 拒む: [`remove`] の拒むもの
/// - 後: [`remove`] の答え (名前は既定の ANSI コードページのバイト) @test(sake::guests fontfile::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`remove`] と同じ
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Va, Flags, Reserved)) -> Result<Reply, End>)]
fn remove_font_resource_ex_a(ctx: &mut Ctx<'_, '_, Gdi>, (name, flags, reserved): (Va, Flags, Reserved)) -> Result<Reply, End> {
    remove(ctx, "RemoveFontResourceExA", Chars::Ansi, name.get(), flags.0, reserved.0)
}

/// `RemoveFontResourceExW(名前, 旗, 予約)`。
///
/// # 契約
/// - 拒む: [`remove`] の拒むもの
/// - 後: [`remove`] の答え (名前は UTF-16) @test(sake::guests fontfilew_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`remove`] と同じ
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Va, Flags, Reserved)) -> Result<Reply, End>)]
fn remove_font_resource_ex_w(ctx: &mut Ctx<'_, '_, Gdi>, (name, flags, reserved): (Va, Flags, Reserved)) -> Result<Reply, End> {
    remove(ctx, "RemoveFontResourceExW", Chars::Wide, name.get(), flags.0, reserved.0)
}

/// `AddFontResourceA(名前)`。旗の無い `AddFontResourceExA`。
///
/// # 契約
/// - 拒む: [`add`] の拒むもの
/// - 後: 旗 0 の [`add`] の答え @test(sake::guests fontpub::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`add`] と同じ
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Va,)) -> Result<Reply, End>)]
fn add_font_resource_a(ctx: &mut Ctx<'_, '_, Gdi>, (name,): (Va,)) -> Result<Reply, End> {
    add(ctx, "AddFontResourceA", Chars::Ansi, name.get(), 0, 0)
}

/// `AddFontResourceW(名前)`。旗の無い `AddFontResourceExW`。
///
/// # 契約
/// - 拒む: [`add`] の拒むもの
/// - 後: 旗 0 の [`add`] の答え @test(sake::guests fontpub::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`add`] と同じ
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Va,)) -> Result<Reply, End>)]
fn add_font_resource_w(ctx: &mut Ctx<'_, '_, Gdi>, (name,): (Va,)) -> Result<Reply, End> {
    add(ctx, "AddFontResourceW", Chars::Wide, name.get(), 0, 0)
}

/// `RemoveFontResourceA(名前)`。旗の無い `RemoveFontResourceExA`。
///
/// # 契約
/// - 拒む: [`remove`] の拒むもの
/// - 後: 旗 0 の [`remove`] の答え @test(sake::guests fontpub::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`remove`] と同じ
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Va,)) -> Result<Reply, End>)]
fn remove_font_resource_a(ctx: &mut Ctx<'_, '_, Gdi>, (name,): (Va,)) -> Result<Reply, End> {
    remove(ctx, "RemoveFontResourceA", Chars::Ansi, name.get(), 0, 0)
}

/// `RemoveFontResourceW(名前)`。旗の無い `RemoveFontResourceExW`。
///
/// # 契約
/// - 拒む: [`remove`] の拒むもの
/// - 後: 旗 0 の [`remove`] の答え @test(sake::guests fontpub::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`remove`] と同じ
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Va,)) -> Result<Reply, End>)]
fn remove_font_resource_w(ctx: &mut Ctx<'_, '_, Gdi>, (name,): (Va,)) -> Result<Reply, End> {
    remove(ctx, "RemoveFontResourceW", Chars::Wide, name.get(), 0, 0)
}
