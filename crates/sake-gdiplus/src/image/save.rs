//! `GdipSaveImageToFile`。処理は [`sake_gdiplus_core::image::save`]。ファイルは kernel32 の出力の入口で作って書く。

use core::fmt::Debug;

use sake::end::End;
use sake::guest::Va;
use sake::win::api::{Api, Dll, api, unsupported};
use sake::win::ctx::Ctx;
use sake::win::leaf::Finished;
use sake::win::step::{Arrived, Carried, Carry, Keep, Resume};
use sake::win::{Answered, Pending, Reply, Whole, state};
use sake_gdiplus_core::image::save::stream::{Done, Put, SaveImageStream};
use sake_gdiplus_core::image::save::{SaveAsk, SaveImageFile, Saved};
use sake_winapi::encoding::Encoding;
use sake_kernel32::output::{self, Created};
use sake_kernel32_core::handles::FileKey;
use sake_save::Save;
use sake_winapi::error::WinError;

use crate::Gdiplus;
use crate::cases::GdiplusCase;
use crate::image::view;
use crate::needs;

/// 絵をファイルか流れに書く関数。
pub static APIS: [Api; 2] = [
    api!(Gdiplus, "GdipSaveImageToStream", narrow step(view) SaveImageStream),
    api!(Gdiplus, "GdipSaveImageToFile", narrow step(view) SaveImageFile),
];

/// 書き終えるのを待つ呼び出し。
#[derive(Clone, Debug, Save)]
pub(crate) struct Writing {
    /// 書き終えたら進める続き。
    resume: Resume,
    /// 書いているファイル。
    file: FileKey,
    /// 書くバイト数。
    len: u64,
    /// プロセスでBMP の符号化器の初めての使用。
    first: bool,
}

/// BMP の符号化器を使ったことを覚え、初めてかを返す。
fn first_use(ctx: &mut Ctx<'_, '_, Gdiplus>) -> bool {
    !core::mem::replace(&mut ctx.dll_mut().encoder_used, true)
}

/// `file` に `bytes` を書く要求を出して、スレッドを止める。
fn write<N: Save + Clone + Debug + 'static>(ctx: &mut Ctx<'_, '_, Gdiplus>, file: FileKey, bytes: Vec<u8>, keep: Keep<N>) -> Result<Carried<Saved, N>, End> {
    let api = keep.api();
    let len: u64 = sake_num::Clamped::clamped(bytes.len());
    let Some(io) = output::write_output(ctx, file, bytes)? else { return Err(unsupported(api, GdiplusCase::ImageNotWritten)) };
    let first = first_use(ctx);
    ctx.dll_mut().writes.insert(io, Writing { resume: keep.resume(), file, len, first });
    Ok(Carried::Later(Reply::Block(Pending::Whole { io, file, reader: Whole::Leaf(Dll::Gdiplus), answer: None })))
}

impl Carry<Gdiplus> for SaveAsk {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, Gdiplus>, keep: Keep<N>) -> Result<Carried<Saved, N>, End> {
        let api = keep.api();
        let saved = match self {
            SaveAsk::Create(name) => match output::create_output(ctx, api, Encoding::Wide, Va::new(name.get()))? {
                Created::File(file) => Saved::Opened(file),
                Created::Failed => Saved::Failed,
                Created::Raised(reply) => return Ok(Carried::Later(reply)),
                Created::NotAFile => return Err(unsupported(api, GdiplusCase::SaveDevice)),
            },
            SaveAsk::Write { file, bytes } => return write(ctx, file, bytes, keep),
            SaveAsk::Discard { file, encoder } => {
                output::release_output(ctx, file);
                Saved::Discarded { first: encoder && first_use(ctx) }
            }
        };
        Ok(Carried::Now(saved, keep))
    }

    fn received(arrived: Arrived<'_>) -> Result<Saved, End> {
        let wrong = || state("絵の書き込みを待つ続きに、違う知らせが届いた");
        let Arrived::Returned(_, blocks) = arrived else { return Err(wrong()) };
        let first = sake_save::read(blocks.first().ok_or_else(wrong)?).map_err(|_| state("初めての保存かが読めない"))?;
        Ok(Saved::Written { first })
    }
}

impl Carry<Gdiplus> for Put {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, Gdiplus>, keep: Keep<N>) -> Result<Carried<Done, N>, End> {
        let api = keep.api();
        let Put { stream, head, rest } = self;
        if needs::stream_position(ctx, api, stream)?.is_none() {
            return Ok(Carried::Now(Done::Foreign, keep));
        }
        let at = sake_num::Clamped::clamped(head.len());
        needs::write_stream(ctx, api, stream, head)?;
        needs::seek_stream(ctx, api, stream, at)?;
        needs::write_stream(ctx, api, stream, rest)?;
        Ok(Carried::Now(Done::Written { first: first_use(ctx) }, keep))
    }

    fn received(_: Arrived<'_>) -> Result<Done, End> {
        Err(state("その場で済む流れへの書き込みに、後からの知らせが届いた"))
    }
}

/// 絵の書き込みが終端した。ファイルを閉じる。
///
/// # 契約
/// - 拒む: 覚えていない要求は `End`。失敗か取消の終端と短い書き込みは `ImageNotWritten`
/// - 後: ファイルを閉じた。続きは待ちが解けてから進める @test(sake::guests gdipsave::the_default_host_matches_windows)
pub(crate) fn settled(ctx: &mut Ctx<'_, '_, Gdiplus>, Finished { io, outcome, .. }: Finished<'_>) -> Result<Answered, End> {
    let writing = ctx.dll().writes.get(&io).ok_or(state("覚えていない絵の書き込み"))?;
    let (api, file, len) = (writing.resume.api(), writing.file, writing.len);
    if outcome != (kome::IoOutcome::Done { transferred: len }) {
        return Err(unsupported(api, GdiplusCase::ImageNotWritten));
    }
    output::close_output(ctx, file, len);
    Ok(Answered { value: 0, error: WinError::SUCCESS })
}

impl Writing {
    /// 続きと、それへ渡す、初めての保存か。
    #[must_use]
    pub(crate) fn arrived(self) -> (Resume, [Vec<u8>; 1]) {
        (self.resume, [sake_save::write(&self.first)])
    }
}
