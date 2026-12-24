//! 族の集まり (GpFontCollection) に、ファイルとメモリの書体を加える関数。測った出力は guest/gdipfam.golden。

use crate::win::api::Dll;
use kome::{IoId, IoOutcome};

use crate::end::End;
use crate::guest::Va;
use crate::svc::files::FileKey;
use crate::win::api::{Api, api, unsupported};
use crate::win::args::{DataLength, GpCollection};
use crate::win::cases::GdiplusCase;
use crate::win::ctx::Ctx;
use crate::win::env::abi::{self, Guest};
use crate::win::error::WinError;
use crate::win::gdiplus::Gdiplus;
use crate::win::gdiplus::font::family::{Collection, add_faces};
use crate::win::gdiplus::needs;
use crate::win::gdiplus::objects;
use crate::win::gdiplus::status::Status;
use crate::win::kernel32::file::{Started, Unstarted, Writers, read_whole, whole_bytes};
use crate::win::{Answered, Pending, Reply, Whole, state};

/// 書体を加える関数。
pub static APIS: [Api; 2] = [
    api!(Gdiplus, "GdipPrivateAddFontFile", typed private_add_font_file),
    api!(Gdiplus, "GdipPrivateAddMemoryFont", typed private_add_memory_font),
];

/// 加えるファイルの読み込みが終端した。中身の族を集まりに加え、ファイルを閉じて答えを返す。
///
/// # 契約
/// - 拒む: 覚えていない要求、表に無いファイルは `End`。失敗か取消の終端と、読む途中で変わったファイルは `FontFileReadFailed`、[`add_faces`] の拒むもの
/// - 後: 中身の書体の族を加えて Ok (書体でなければ何も加えない)。最後のエラーは 0 @test(sake::guests gdipfam::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 要求を外した後で止まる
/// - 順序: 加えてからファイルを閉じる
///
/// 篩型で絞らない: 切れ端はどの長さでも (読むだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, IoId, FileKey, IoOutcome, &[u8]) -> Result<Answered, End>)]
pub(in crate::win) fn settled(ctx: &mut Ctx<'_, '_, Gdiplus>, io: IoId, file: FileKey, outcome: IoOutcome, data: &[u8]) -> Result<Answered, End> {
    const API: &str = "GdipPrivateAddFontFile";
    let collection = ctx.dll_mut().font_reads.remove(&io).ok_or(state("集まりの無い書体のファイルの読み込み"))?;
    let expected = ctx.core().files.length(file).ok_or(state("読んでいる書体のファイルが表に無い"))?;
    let bytes = whole_bytes(outcome, expected, data)?.ok_or(unsupported(API, GdiplusCase::FontFileReadFailed))?;
    add_faces(ctx, API, collection, bytes, true)?;
    let (_, core, env) = ctx.parts();
    core.files.finish_reading(file, expected, env.host);
    Ok(Answered { value: Status::Ok.code(), error: WinError::SUCCESS })
}

/// `GdipPrivateAddFontFile(集まり, 名前)`。
///
/// # 契約
/// - 拒む: [`needs::added_path`] の拒む名前、[`objects::held_object`] の拒むもの、共有できないか 4 GiB を超えるか読み込みを出せないファイルなら `End`
/// - 後: 集まりか名前が NULL なら InvalidParameter。空の名前は ERROR_INVALID_PARAMETER、無いファイルは ERROR_FILE_NOT_FOUND で FileNotFound、ディレクトリは ERROR_ACCESS_DENIED で GenericError、空のファイルは ERROR_FILE_INVALID で Ok。他は読み込みを出してスレッドを止め、読み終えたら [`settled`] で答える @test(sake::guests gdipfam::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書くかファイルを開く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpCollection, Va)) -> Result<Reply, End>)]
fn private_add_font_file(ctx: &mut Ctx<'_, '_, Gdiplus>, (collection, name): (GpCollection, Va)) -> Result<Reply, End> {
    const API: &str = "GdipPrivateAddFontFile";
    if let Err(status) = objects::held_object::<Collection>(ctx, API, collection.0)? {
        return Ok(status.reply());
    }
    if name.get() == 0 {
        return Ok(Status::InvalidParameter.reply());
    }
    let read = abi::read_vec(ctx.process(), ctx.env(), name, 2).or_fault()?;
    match ctx.or_raise(read) {
        Ok(first) if first == [0, 0] => return ctx.fail(WinError::INVALID_PARAMETER, Status::FileNotFound.code()),
        Ok(_) => {}
        Err(reply) => return Ok(reply),
    }
    let path = match needs::added_path(ctx, API, name.get())? {
        Ok(path) => path,
        Err(reply) => return Ok(reply),
    };
    match read_whole(ctx, &path, Writers::Allowed)? {
        Ok(Started::Missing) | Err(Unstarted::NoDirectory) => ctx.fail(WinError::FILE_NOT_FOUND, Status::FileNotFound.code()),
        Ok(Started::Empty) => ctx.fail(WinError::FILE_INVALID, Status::Ok.code()),
        Ok(Started::Reading(io, file)) => {
            ctx.dll_mut().font_reads.insert(io, collection.0);
            Ok(Reply::Block(Pending::Whole { io, file, reader: Whole::Leaf(Dll::Gdiplus), answer: None }))
        }
        Err(Unstarted::Unopenable) => ctx.fail(WinError::ACCESS_DENIED, Status::GenericError.code()),
        Err(Unstarted::Shared | Unstarted::TooLarge | Unstarted::NoResources) => Err(unsupported(API, GdiplusCase::UnopenableFontFile)),
    }
}

/// `GdipPrivateAddMemoryFont(集まり, 中身, 大きさ)`。
///
/// # 契約
/// - 拒む: [`add_faces`] の拒むもの
/// - 後: 集まりか中身が NULL か、大きさが正でなければ InvalidParameter。他は中身の書体の族を加えて Ok (書体でなければ何も加えない) @test(sake::guests gdipfam::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 前の面を加えた後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpCollection, Va, DataLength)) -> Result<Reply, End>)]
fn private_add_memory_font(ctx: &mut Ctx<'_, '_, Gdiplus>, (collection, font, size): (GpCollection, Va, DataLength)) -> Result<Reply, End> {
    const API: &str = "GdipPrivateAddMemoryFont";
    if let Err(status) = objects::held_object::<Collection>(ctx, API, collection.0)? {
        return Ok(status.reply());
    }
    let Some(size) = usize::try_from(size.0.cast_signed()).ok().filter(|size| *size > 0 && font.get() != 0) else { return Ok(Status::InvalidParameter.reply()) };
    let read = abi::read_vec(ctx.process(), ctx.env(), font, size).or_fault()?;
    match ctx.or_raise(read) {
        Ok(bytes) => add_faces(ctx, API, collection.0, &bytes, false).map(|()| Status::Ok.reply()),
        Err(reply) => Ok(reply),
    }
}
