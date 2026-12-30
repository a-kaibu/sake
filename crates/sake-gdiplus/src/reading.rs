//! ファイルを読む頼み ([`Wanted`]) の運び方。読み込みを出してスレッドを止め、読み終えたら続きを進める。

use std::fmt::Debug;

use sake::end::End;
use sake::guest::Va;
use sake::win::api::Dll;
use sake::win::ctx::Ctx;
use sake::win::kernel32::file::{Started, Unstarted, Writers, read_whole, whole_bytes};
use sake::win::leaf::Finished;
use sake::win::step::{Arrived, Carried, Carry, Keep, Resume};
use sake::win::{Answered, Pending, Reply, Whole, state};
use sake_gdiplus_core::reading::{Failure, Got, Wanted};
use sake_kernel32::folders::Named;
use sake_save::Save;
use sake_winapi::error::WinError;

use crate::Gdiplus;
use crate::cases::GdiplusCase;
use crate::needs;

/// 読み終えるのを待つ呼び出し。
#[derive(Clone, Debug, Save)]
pub(crate) struct Reading {
    /// 読み終えたら進める続き。
    resume: Resume,
    /// 読んでいるファイル。
    file: sake_kernel32_core::handles::FileKey,
    /// ほかの書き手を許して開いた (書体のファイル)。
    writers: bool,
    /// 読んだ中身。
    data: Option<Vec<u8>>,
}

impl Carry<Gdiplus> for Wanted {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, Gdiplus>, keep: Keep<N>) -> Result<Carried<Got, N>, End> {
        let got = match self {
            Wanted::Open { name, writers, clear } => return open(ctx, (name.get(), writers, clear), keep),
            Wanted::Keep(file) => {
                needs::keep_file(ctx, file);
                Got::Done
            }
            Wanted::Finish { file, read } => {
                needs::close_file(ctx, file, read);
                Got::Done
            }
            Wanted::Block(size) => Got::Block(ctx.heap_alloc_zeroed(size)?),
        };
        Ok(Carried::Now(got, keep))
    }

    fn received(arrived: Arrived<'_>) -> Result<Got, End> {
        let wrong = || state("ファイルの読み込みを待つ続きに、違う知らせが届いた");
        let Arrived::Returned(_, blocks) = arrived else { return Err(wrong()) };
        let (Some(data), Some(file)) = (blocks.first(), blocks.get(1)) else { return Err(wrong()) };
        let file = sake_save::read(file).map_err(|_| state("読んだファイルの番号が読めない"))?;
        Ok(Got::Read { file, data: data.clone() })
    }
}

/// 名前 `name` のファイルを開いて読み込みを出し、スレッドを止める。開けなければその訳を返す。
fn open<N: Save + Clone + Debug + 'static>(ctx: &mut Ctx<'_, '_, Gdiplus>, (name, writers, clear): (u32, bool, Va), keep: Keep<N>) -> Result<Carried<Got, N>, End> {
    let api = keep.api();
    let path = match needs::named_path(ctx, api, name)? {
        Named::Path(path) => path,
        Named::Fail(error) => return Ok(Carried::Now(Got::Failed(Failure::Name(error)), keep)),
        Named::Raise(reply) => return Ok(Carried::Later(reply)),
    };
    let sharing = if writers { Writers::Allowed } else { Writers::Refused };
    let why = match read_whole(ctx, &path, sharing)? {
        Ok(Started::Reading(io, file)) => {
            // 出力先に書けないことは、ここで呼び出し元の例外になる。
            if clear.get() != 0 && let Err(reply) = ctx.write_or_raise(clear, &[0; 4])? {
                needs::close_file(ctx, file, 0);
                return Ok(Carried::Later(reply));
            }
            ctx.dll_mut().reads.insert(io, Reading { resume: keep.resume(), file, writers, data: None });
            return Ok(Carried::Later(Reply::Block(Pending::Whole { io, file, reader: Whole::Leaf(Dll::Gdiplus), answer: None })));
        }
        Ok(Started::Missing) => Failure::Missing,
        Ok(Started::Empty) => Failure::Empty,
        Err(Unstarted::NoDirectory) => Failure::NoDirectory,
        Err(Unstarted::Shared) => Failure::Shared,
        Err(Unstarted::Unopenable) => Failure::Unopenable,
        Err(Unstarted::TooLarge) => Failure::TooLarge,
        Err(Unstarted::NoResources) => Failure::NoResources,
    };
    Ok(Carried::Now(Got::Failed(why), keep))
}

/// 読み込みが終端した。中身を覚える。
///
/// # 契約
/// - 拒む: 覚えていない要求、表に無いファイルは `End`。失敗か取消の終端と、読む途中で変わったファイルは、絵なら `UnmeasuredImage`、書体なら `FontFileReadFailed`
/// - 後: 中身を覚えた。続きは待ちが解けてから進める @test(sake::guests gdipfile::the_default_host_matches_windows) @test(sake::guests gdipfam::the_default_host_matches_windows)
pub(crate) fn settled(ctx: &mut Ctx<'_, '_, Gdiplus>, Finished { io, file, outcome, data }: Finished<'_>) -> Result<Answered, End> {
    let expected = ctx.core().files.length(file).ok_or(state("読んでいるファイルが表に無い"))?;
    let reading = ctx.dll_mut().reads.get_mut(&io).ok_or(state("覚えていないファイルの読み込み"))?;
    let case = if reading.writers { GdiplusCase::FontFileReadFailed } else { GdiplusCase::UnmeasuredImage };
    let api = reading.resume.api();
    reading.data = Some(whole_bytes(outcome, expected, data)?.ok_or_else(|| sake::win::api::unsupported(api, case))?.to_vec());
    Ok(Answered { value: 0, error: WinError::SUCCESS })
}

impl Reading {
    /// 続きと、それへ渡す中身とファイルの番号。
    ///
    /// # 契約
    /// - 拒む: 読み終えていなければ `End`
    /// - 後: 中身と番号の組 @test(sake::guests gdipfile::the_default_host_matches_windows)
    pub(crate) fn arrived(self) -> Result<(Resume, [Vec<u8>; 2]), End> {
        let data = self.data.ok_or(state("読み終えていないファイルの待ちが解けた"))?;
        Ok((self.resume, [data, sake_save::write(&self.file)]))
    }
}
