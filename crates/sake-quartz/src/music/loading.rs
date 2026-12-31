//! RenderFile でファイルを読み込む。

use sake::win::args::ComObject;
use kome::Duration;
use sake::end::End;
use sake::guest::Va;
use sake::host::SoundStream;
use sake::win::api::{Dll, unsupported};
use sake_quartz_core::cases::QuartzCase;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::leaf::Finished;
use sake::win::kernel32::file::{Started, Unstarted, whole_bytes};
use sake::win::ole32::com::S_OK;
use sake::win::{Answered, Pending, Reply, Whole, state};
use sake_quartz_core::playback::{FilterState, Playback};
use super::super::events::{self};
use sake_quartz_core::score::{self, Gap, Unread};
use super::super::{Quartz, needs};
use super::*;

/// 最後のエラーを 0 にして `answer` を返す。
#[flux_rs::spec(fn(&mut Ctx<Quartz>, u32) -> Result<Reply, End>)]
pub(super) fn cleared(ctx: &mut Ctx<'_, '_, Quartz>, answer: u32) -> Result<Reply, End> {
    ctx.set_last_error(WinError::SUCCESS)?;
    Ok(Reply::Return(answer))
}

/// IGraphBuilder::RenderFile。
///
/// # 契約
/// - 拒む: フィルタグラフでないポインタ、NULL でない再生の並び、音楽を読み込んだ後の二度目、無いの他の理由で開けないファイルは `End`
/// - 後: 名前が NULL なら E_POINTER (最後のエラーは変えない)、無いファイルは ERROR_FILE_NOT_FOUND、途中が無ければ ERROR_PATH_NOT_FOUND で VFW_E_NOT_FOUND、空のファイルは 0x80040265。他はファイルの読み込みを出してスレッドを止め、[`settled`] で答える @test(sake::guests graphmidi::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Quartz>, (ComObject, Va, Va)) -> Result<Reply, End>)]
pub(crate) fn render_file(ctx: &mut Ctx<'_, '_, Quartz>, (this, name, list): (ComObject, Va, Va)) -> Result<Reply, End> {
    const API: &str = "IGraphBuilder::RenderFile";
    let rendered = graph(ctx, API, this.0)?.song.is_some();
    if list.get() != 0 {
        return Err(unsupported(API, QuartzCase::PlayList));
    }
    if name.get() == 0 {
        return Ok(Reply::Return(E_POINTER));
    }
    if rendered {
        return Err(unsupported(API, QuartzCase::SecondRender));
    }
    let path = match needs::song_path(ctx, API, name.get())? {
        Ok(path) => path,
        Err(reply) => return Ok(reply),
    };
    match needs::read_song(ctx, &path)? {
        Ok(Started::Reading(io, file)) => {
            ctx.dll_mut().songs.reads.insert(io, this.0);
            Ok(Reply::Block(Pending::Whole { io, file, reader: Whole::Leaf(Dll::Quartz), answer: None }))
        }
        Ok(Started::Missing) => ctx.fail(WinError::FILE_NOT_FOUND, VFW_E_NOT_FOUND),
        Ok(Started::Empty) => cleared(ctx, UNKNOWN_FILE),
        Err(Unstarted::NoDirectory) => ctx.fail(WinError::PATH_NOT_FOUND, VFW_E_NOT_FOUND),
        Err(Unstarted::Unopenable | Unstarted::Shared | Unstarted::TooLarge | Unstarted::NoResources) => Err(unsupported(API, QuartzCase::UnopenableFile)),
    }
}

/// 音楽のファイルの読み込みが終端した。中身から終わりの時刻を決め、ファイルを閉じて答える。
///
/// # 契約
/// - 拒む: 覚えていない要求、表に無いファイル、解放したフィルタグラフは `End`。失敗か取消の終端、読む途中で変わったファイル、MIDI でない中身と測っていない形は `Unsupported`
/// - 後: 読める MIDI ならフィルタグラフの頭で止まった音楽にして S_OK、壊れた MIDI なら何も読み込まずに 0x80040266。最後のエラーは 0 @test(sake::guests graphmidi::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 要求を外した後で止まる
#[flux_rs::spec(fn(&mut Ctx<Quartz>, Finished) -> Result<Answered, End>)]
pub(crate) fn settled(ctx: &mut Ctx<'_, '_, Quartz>, Finished { io, file, outcome, data }: Finished<'_>) -> Result<Answered, End> {
    const API: &str = "IGraphBuilder::RenderFile";
    let this = ctx.dll_mut().songs.reads.remove(&io).ok_or(state("覚えていない音楽のファイルの読み込み"))?;
    let expected = ctx.core().files.length(file).ok_or(state("読んでいる音楽のファイルが表に無い"))?;
    let bytes = whole_bytes(outcome, expected, data)?.ok_or(unsupported(API, QuartzCase::UnopenableFile))?;
    let value = match score::length(bytes) {
        Ok(length) => {
            let stream = ctx.dll_mut().songs.insert(bytes).ok_or(End::Limit(kome::Resource::Objects))?;
            graph(ctx, API, this)?.song = Some((stream, Playback::new(Duration::from_nanos(length))));
            S_OK
        }
        Err(Unread::Empty) => UNKNOWN_FILE,
        Err(Unread::Broken) => BROKEN_FILE,
        Err(Unread::Unmeasured(gap)) => {
            let case = match gap {
                Gap::Division => QuartzCase::MidiDivision,
                Gap::TooLong => QuartzCase::MidiTooLong,
                Gap::NotMidi => QuartzCase::NotMidi,
            };
            return Err(unsupported(API, case));
        }
    };
    let (_, core, env) = ctx.parts();
    core.files.finish_reading(file, expected, env.host);
    Ok(Answered { value, error: WinError::SUCCESS })
}

/// 止まっていたなら最後のエラーを 0 にして S_FALSE、他は最後のエラーを変えずに S_OK (実機は止まった所からの用意を別のスレッドで進める)。
///
/// # 契約
/// - 拒む: スレッド環境に書けなければ `End`
/// - 後: 上の答え @test(sake::guests graphmidi::the_default_host_matches_windows)
pub(super) fn started(ctx: &mut Ctx<'_, '_, Quartz>, before: FilterState) -> Result<Reply, End> {
    match before {
        FilterState::Stopped => cleared(ctx, S_FALSE),
        FilterState::Paused | FilterState::Running => Ok(Reply::Return(S_OK)),
    }
}

/// 終わりの出来事を列に足してから、読み込んだ音楽の流れと再生の状態。
pub(super) fn loaded<'c>(ctx: &'c mut Ctx<'_, '_, Quartz>, api: &'static str, this: u32) -> Result<(SoundStream, &'c mut Playback), End> {
    events::sync(ctx, api, this)?;
    let (stream, playback) = graph(ctx, api, this)?.song.as_mut().ok_or(unsupported(api, QuartzCase::EmptyGraph))?;
    Ok((*stream, playback))
}
