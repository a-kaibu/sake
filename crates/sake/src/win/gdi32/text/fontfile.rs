//! ファイルのフォントの登録 (gdi32 の `AddFontResourceExA`・`AddFontResourceExW`・`RemoveFontResourceExA`・
//! `RemoveFontResourceExW`)。
//!
//! Windows 実機で測った:
//! - 無いファイルの名前は、旗が FR_PRIVATE でも 0 でも、登録は 0 で最後のエラーは ERROR_FILE_NOT_FOUND
//!   (guest/fontfile.golden の missing.private・missing.public)。外すのも 0 と ERROR_FILE_NOT_FOUND (missing.remove)。
//! - あるファイルの FR_PRIVATE の登録 (808 の日本語版 Windows、guest/fontfilew.ja-golden の add) はフォントの数
//!   (OS/2 に cp932 のカバレッジのあるフォントは文字集合つきの面が別に数えられて 2) を返し、成功しても最後のエラーを
//!   ERROR_FILE_NOT_FOUND にする。登録したフォントは名前で選べる (kz)。
//! - 外すのは登録の数だけ TRUE、残りが無ければ 0 で、どちらも最後のエラーは ERROR_FILE_NOT_FOUND (remove・remove.again)。
//! - A 版は名前を既定の ANSI コードページから読むだけで同じ (Windows の A 版は名前を UTF-16 にして W 版に渡す)。
//!
//! 登録はファイル全体を読み終えてから答える ([`crate::win::leaf::Reads`])。

#[cfg(kani)]
mod proofs;

use sake_save::Save;
use crate::guest::Va;
use crate::win::args::{Flags, Reserved};
use kome::{IoId, IoOutcome};

use crate::end::End;
use crate::host::FoldedPath;
use crate::svc::files::FileKey;
use crate::win::leaf::Shelf;
use crate::win::api::{Api, Dll, TRUE, api, unsupported};
use crate::win::cases::Gdi32Case;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::gdi32::Gdi;
use crate::win::gdi32::needs::font_path;
use crate::win::kernel32::file::{Started, Unstarted, Writers, read_whole, whole_bytes};
use crate::win::kernel32::folders::Chars;
use crate::win::{Answered, Pending, Reply, Whole, state};

use super::font::{Source, face_count};

/// ファイルのフォントの関数。
pub static APIS: [Api; 4] = [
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
}

/// Windows で測った旗 (0 と FR_PRIVATE) と NULL の予約の組か。
///
/// # 契約
/// - 後: 旗が 0 か FR_PRIVATE で、予約が NULL なら真 @kani(gdi_font_file_flags)
///
/// 篩型で絞らない: 旗と予約はどの値でも (比べるだけ)
const fn measured_flags(flags: u32, reserved: u32) -> bool {
    (flags == 0 || flags == FR_PRIVATE) && reserved == 0
}

/// 登録の共通: 測った旗か確かめ、名前の先のファイル全体の読み込みを始める。
///
/// # 契約
/// - 拒む: 0 と FR_PRIVATE 以外の旗か NULL でない予約、[`font_path`] の拒む名前、FR_PRIVATE でない旗のあるファイル、空のファイル、
///   開けない・共有できない・4 GiB を超える・読み込みを出せないファイル (どれも Windows で測っていない) なら `End`
/// - 後: 無いファイルは 0 と ERROR_FILE_NOT_FOUND (guest/fontfile.golden の missing.*)。あるファイルは読み込みを出して
///   スレッドを止め、読み終えたら [`settled`] で答える。読めない名前は access violation の答え @test(sake::guests fontfile::the_default_host_matches_windows) @test(sake::guests fontfilew_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書くかファイルを開く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, Chars, u32, u32, u32) -> Result<Reply, End>)]
fn add(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, chars: Chars, name: u32, flags: u32, reserved: u32) -> Result<Reply, End> {
    if !measured_flags(flags, reserved) {
        return Err(unsupported(api, Gdi32Case::UnmeasuredFontFileFlags));
    }
    let path = match font_path(ctx, api, name, chars)? {
        Ok(path) => path,
        Err(reply) => return Ok(reply),
    };
    match read_whole(ctx, &path, Writers::Allowed)? {
        Ok(Started::Missing) => ctx.fail(WinError::FILE_NOT_FOUND, 0),
        Ok(Started::Reading(io, file)) if flags == FR_PRIVATE => {
            ctx.dll_mut().font_reads.insert(io, FontRead { api: Shelf::BASE.own(Dll::Gdi32, api)?, path: path.folded() });
            Ok(Reply::Block(Pending::Whole { io, file, reader: Whole::Leaf(Dll::Gdi32), answer: None }))
        }
        Ok(Started::Reading(..)) => Err(unsupported(api, Gdi32Case::PublicFileFont)),
        Ok(Started::Empty) => Err(unsupported(api, Gdi32Case::EmptyFontFile)),
        Err(Unstarted::NoDirectory | Unstarted::Unopenable | Unstarted::Shared | Unstarted::TooLarge | Unstarted::NoResources) => Err(unsupported(api, Gdi32Case::UnopenableFontFile)),
    }
}

/// 登録のファイルの読み込みが終端した。中身をフォントとして登録し、ファイルを閉じて答えを返す。
///
/// # 契約
/// - 拒む: 覚えていない要求、表に無いファイルは `End`。失敗か取消の終端、読む途中で変わったファイル、TrueType として読めない中身
///   (Windows で測っていない) は登録の関数の `Unsupported`
/// - 後: 道筋を出どころにして登録し、フォントの数 ([`face_count`]) と ERROR_FILE_NOT_FOUND (guest/fontfilew.ja-golden の add) @test(sake::guests fontfilew_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 要求を外した後で止まる
/// - 順序: 登録してからファイルを閉じる
///
/// 篩型で絞らない: 切れ端はどの長さでも (読むだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, IoId, FileKey, IoOutcome, &[u8]) -> Result<Answered, End>)]
pub(in crate::win) fn settled(ctx: &mut Ctx<'_, '_, Gdi>, io: IoId, file: FileKey, outcome: IoOutcome, data: &[u8]) -> Result<Answered, End> {
    let read = ctx.dll_mut().font_reads.remove(&io).ok_or(state("登録の無いフォントのファイルの読み込み"))?;
    let expected = ctx.core().files.length(file).ok_or(state("読んでいるフォントのファイルが表に無い"))?;
    let Some(bytes) = whole_bytes(outcome, expected, data)? else { return Err(unsupported(read.api.name, Gdi32Case::FontFileReadFailed)) };
    let ttf = super::ttf::parse(bytes).ok_or(unsupported(read.api.name, Gdi32Case::UnreadableTrueTypeFont))?;
    let count = face_count(&ttf);
    ctx.dll_mut().register(Source::File(read.path), ttf, bytes);
    let (_, core, env) = ctx.parts();
    core.files.finish_reading(file, expected, env.host);
    Ok(Answered { value: count, error: WinError::FILE_NOT_FOUND })
}

/// 外すことの共通: 測った旗か確かめ、名前の道筋の登録を一つ外す。
///
/// # 契約
/// - 拒む: 0 と FR_PRIVATE 以外の旗か NULL でない予約、[`font_path`] の拒む名前なら `End`
/// - 後: 道筋の同じ登録があれば一つ外して TRUE、無ければ (無いファイルも) 0。どちらも最後のエラーは ERROR_FILE_NOT_FOUND
///   (guest/fontfile.golden の missing.remove、guest/fontfilew.ja-golden の remove・remove.again)。読めない名前は access violation の答え @test(sake::guests fontfile::the_default_host_matches_windows) @test(sake::guests fontfilew_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, Chars, u32, u32, u32) -> Result<Reply, End>)]
fn remove(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, chars: Chars, name: u32, flags: u32, reserved: u32) -> Result<Reply, End> {
    if !measured_flags(flags, reserved) {
        return Err(unsupported(api, Gdi32Case::UnmeasuredFontFileFlags));
    }
    let path = match font_path(ctx, api, name, chars)? {
        Ok(path) => Source::File(path.folded()),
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
