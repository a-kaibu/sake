//! 動画の装置を開き、ファイルを読み終えて装置にする。

use sake_winmm_core::movie::motion::Motion;
use kome::Duration;
use sake::end::End;
use sake::guest::Va;
use sake::win::api::{Dll, unsupported};
use crate::cases::WinmmCase;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::kernel32::file::{Started, Unstarted, whole_bytes};
use sake::win::leaf::Finished;
use sake::win::{Answered, Pending, Reply, Whole, state};
use sake_winmm_core::movie::Movie;
use super::super::needs::{self};
use super::super::Winmm;
use sake_winmm_core::code::Code;
use super::super::mci;
use super::*;

/// MCI_OPEN: 名前が番地 `element` にある動画を開く。番号は `answer` に書く。
///
/// # 契約
/// - 拒む: 別の動画を開いたままの二つ目、空か開けないファイル、読めない名前は `End`
/// - 後: 無いファイルは装置の番号を書いて MCIERR_FILE_NOT_FOUND (最後のエラーは 0)。開いている動画のファイルなら MCIERR_DEVICE_OPEN (最後のエラーは変えない)。他はファイルの読み込みを出してスレッドを止め、[`settled`] で答える @test(sake::guests mcistop::the_default_host_matches_windows) @test(sake::guests mcivideo::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, u32, Va) -> Result<Reply, End>)]
pub fn open(ctx: &mut Ctx<'_, '_, Winmm>, element: u32, answer: Va) -> Result<Reply, End> {
    let path = match needs::movie_path(ctx, API, element)? {
        Ok(path) => path,
        Err(reply) => return Ok(reply),
    };
    if let Some(player) = &ctx.dll().movies.player {
        return if player.path == path.folded() { Ok(Reply::Return(Code::DeviceOpen.word())) } else { Err(unsupported(API, WinmmCase::SecondMovie)) };
    }
    let id = mci::lowest_free(ctx.dll())?;
    match needs::read_movie(ctx, &path)? {
        Ok(Started::Reading(io, file)) => {
            ctx.dll_mut().movies.reads.insert(io, MovieRead { id, path: path.folded(), answer });
            Ok(Reply::Block(Pending::Whole { io, file, reader: Whole::Leaf(Dll::Winmm), answer: None }))
        }
        Ok(Started::Missing) => {
            mci::write_number(ctx, API, answer, id)?;
            ctx.dll_mut().mci.used = true;
            ctx.set_last_error(WinError::SUCCESS)?;
            Ok(Reply::Return(Code::FileNotFound.word()))
        }
        Ok(Started::Empty) | Err(Unstarted::NoDirectory | Unstarted::Unopenable | Unstarted::Shared | Unstarted::TooLarge | Unstarted::NoResources) => Err(unsupported(API, WinmmCase::UnopenableMovie)),
    }
}

/// 動画のファイルの読み込みが終端した。中身を動画として開き、ファイルを閉じて答える。
///
/// # 契約
/// - 拒む: 覚えていない要求、表に無いファイルは `End`。失敗か取消の終端、読む途中で変わったファイル、復号できない中身は `Unsupported`
/// - 後: 装置を開き、番号を書いて 0。最後のエラーは、32 ビットのプロセスで最初の MCI の命令なら ERROR_MOD_NOT_FOUND、他は 0 @test(sake::guests x64mcistop::the_default_host_matches_windows) @test(sake::guests mcistop::the_default_host_matches_windows) @test(sake::guests mcivideo::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 要求を外した後で止まる
#[flux_rs::spec(fn(&mut Ctx<Winmm>, Finished) -> Result<Answered, End>)]
pub fn settled(ctx: &mut Ctx<'_, '_, Winmm>, Finished { io, file, outcome, data }: Finished<'_>) -> Result<Answered, End> {
    let read = ctx.dll_mut().movies.reads.remove(&io).ok_or(state("覚えていない動画のファイルの読み込み"))?;
    let expected = ctx.core().files.length(file).ok_or(state("読んでいる動画のファイルが表に無い"))?;
    let bytes = whole_bytes(outcome, expected, data)?.ok_or(unsupported(API, WinmmCase::UnopenableMovie))?;
    let start = Movie::open(bytes).map_err(|_| unsupported(API, WinmmCase::BrokenMovie))?;
    mci::write_number(ctx, API, read.answer, read.id)?;
    let (winmm, core, env) = ctx.parts();
    core.files.finish_reading(file, expected, env.host);
    let motion = Motion::Stopped { at: Duration::from_nanos(0) };
    winmm.movies.player = Some(Player { id: read.id, path: read.path, movie: start.clone(), start, motion, format: TimeFormat::default(), ends: TimeFormat::default(), notify: None, stage: None, sounding: false });
    let first = !std::mem::replace(&mut winmm.mci.used, true);
    // x64 の Windows は最初の命令でも 0 を残す (guest/x64mcipause.golden)。
    let error = if first && !ctx.view().is_wide() { WinError::MOD_NOT_FOUND } else { WinError::SUCCESS };
    Ok(Answered { value: 0, error })
}
