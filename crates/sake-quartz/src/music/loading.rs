//! RenderFile の読み込みを出して、読み終えた中身を渡す。

use sake::end::End;
use sake::win::api::{Dll, unsupported};
use sake::win::ctx::Ctx;
use sake::win::leaf::Finished;
use sake::win::kernel32::file::{Started, Unstarted, whole_bytes};
use sake::win::step::{Arrived, Carried, Carry, Keep, ended};
use sake::win::{Answered, Pending, Reply, Whole, state};
use sake::win::error::WinError;
use sake_quartz_core::cases::QuartzCase;
use sake_quartz_core::loading::{Open, Opened, loaded};
use sake_save::Save;
use super::super::view::controls;
use super::super::{Quartz, needs};

impl Carry<Quartz> for Open {
    fn carry<N: Save + Clone + core::fmt::Debug + 'static>(self, ctx: &mut Ctx<'_, '_, Quartz>, keep: Keep<N>) -> Result<Carried<Opened, N>, End> {
        let path = match needs::song_path(ctx, keep.api(), self.name.get())? {
            Ok(path) => path,
            Err(needs::Unpathed::Raise(reply)) => return Ok(Carried::Later(reply)),
            Err(needs::Unpathed::Fail(error)) => return Ok(Carried::Now(Opened::Unnamed(error), keep)),
        };
        let opened = match needs::read_song(ctx, &path)? {
            Ok(Started::Reading(io, file)) => {
                ctx.dll_mut().songs.reads.insert(io, self.graph.0);
                return Ok(Carried::Later(Reply::Block(Pending::Whole { io, file, reader: Whole::Leaf(Dll::Quartz), answer: None })));
            }
            Ok(Started::Missing) => Opened::Missing,
            Ok(Started::Empty) => Opened::Empty,
            Err(Unstarted::NoDirectory) => Opened::NoDirectory,
            Err(Unstarted::Unopenable | Unstarted::Shared | Unstarted::TooLarge | Unstarted::NoResources) => Opened::Unopenable,
        };
        Ok(Carried::Now(opened, keep))
    }

    fn received(_: Arrived<'_>) -> Result<Opened, End> {
        Err(state("quartz の開く頼みは続きを持たない"))
    }
}

/// 音楽のファイルの読み込みが終端した。中身を [`loaded`] に渡し、ファイルを閉じて答える。
///
/// # 契約
/// - 拒む: 覚えていない要求、表に無いファイルは `End`。失敗か取消の終端と読む途中で変わったファイルは `Unsupported`。[`loaded`] の拒むもの
/// - 後: [`loaded`] の答え。最後のエラーは 0 @test(sake::guests graphmidi::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 要求を外した後で止まる
#[flux_rs::spec(fn(&mut Ctx<Quartz>, Finished) -> Result<Answered, End>)]
pub(crate) fn settled(ctx: &mut Ctx<'_, '_, Quartz>, Finished { io, file, outcome, data }: Finished<'_>) -> Result<Answered, End> {
    const API: &str = "IGraphBuilder::RenderFile";
    let this = ctx.dll_mut().songs.reads.remove(&io).ok_or(state("覚えていない音楽のファイルの読み込み"))?;
    let expected = ctx.core().files.length(file).ok_or(state("読んでいる音楽のファイルが表に無い"))?;
    let bytes = whole_bytes(outcome, expected, data)?.ok_or(unsupported(API, QuartzCase::UnopenableFile))?;
    let value = loaded(controls(ctx), sake::win::args::ComObject(this), bytes).map_err(|halt| ended(API, halt))?;
    let (_, core, env) = ctx.parts();
    core.files.finish_reading(file, expected, env.host);
    Ok(Answered { value, error: WinError::SUCCESS })
}
