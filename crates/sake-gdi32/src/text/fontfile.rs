//! ファイルのフォントの関数の表と、その頼み ([`Wanted`]) の運び方。名前を読んで開き、全体を読み終えるまで待つ。

use sake_winapi::args::{Ansi, Wide};
use std::fmt::Debug;

use sake::end::End;
use sake::host::FoldedPath;
use sake::win::api::{Api, Dll, api, unsupported};
use sake::win::ctx::Ctx;
use sake::win::kernel32::file::{Started, Unstarted, Writers, read_whole, whole_bytes};
use sake::win::leaf::Finished;
use sake::win::step::{Arrived, Carried, Carry, Keep, Resume};
use sake::win::{Answered, Pending, Reply, Whole, state};
use sake_gdi32_core::fontfiles::{Add, AddEx, Fonting, Got, Remove, RemoveEx, Wanted};
use sake_winapi::encoding::Encoding;
use sake_save::Save;
use sake_winapi::error::WinError;

use crate::cases::Gdi32Case;
use crate::needs::font_path;
use crate::Gdi;

/// ファイルのフォントの関数。
pub static APIS: [Api; 8] = [
    api!(Gdi32, "AddFontResourceA", narrow step(fonting) Add<Ansi>),
    api!(Gdi32, "AddFontResourceW", narrow step(fonting) Add<Wide>),
    api!(Gdi32, "RemoveFontResourceA", narrow step(fonting) Remove<Ansi>),
    api!(Gdi32, "RemoveFontResourceW", narrow step(fonting) Remove<Wide>),
    api!(Gdi32, "AddFontResourceExA", narrow step(fonting) AddEx<Ansi>),
    api!(Gdi32, "AddFontResourceExW", narrow step(fonting) AddEx<Wide>),
    api!(Gdi32, "RemoveFontResourceExA", narrow step(fonting) RemoveEx<Ansi>),
    api!(Gdi32, "RemoveFontResourceExW", narrow step(fonting) RemoveEx<Wide>),
];

/// ファイルのフォントの関数の借りる状態。
fn fonting<'a>(ctx: &'a mut Ctx<'_, '_, Gdi>) -> Fonting<'a> {
    let process = ctx.core().process;
    let (gdi, _, _, env) = ctx.layers();
    Fonting { registry: &mut gdi.registry, public_added: &mut gdi.public_font_added, guest: sake::win::step::Guest::new(env, process) }
}

/// 読み終えるのを待つ呼び出し。
#[derive(Clone, Debug, Save)]
pub(crate) struct Reading {
    /// 読み終えたら進める続き。
    resume: Resume,
    /// 読んでいるファイル。
    file: sake_kernel32_core::handles::FileKey,
    /// ファイルの道筋。
    path: FoldedPath,
    /// 読んだ中身。
    data: Option<Vec<u8>>,
}

/// 名前の引数の道筋。読めない名前は呼び出し元の例外の答えを `Err` で返す。
fn located(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, (name, encoding): (u32, Encoding)) -> Result<Result<sake::host::HostPath, Reply>, End> {
    font_path(ctx, api, name, encoding)
}

impl Carry<Gdi> for Wanted {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, Gdi>, keep: Keep<N>) -> Result<Carried<Got, N>, End> {
        let api = keep.api();
        let got = match self {
            Wanted::Locate { name, encoding } => match located(ctx, api, (name.get(), encoding))? {
                Ok(path) => Got::Located(path.folded()),
                Err(reply) => return Ok(Carried::Later(reply)),
            },
            Wanted::Open { name, encoding } => {
                let path = match located(ctx, api, (name.get(), encoding))? {
                    Ok(path) => path,
                    Err(reply) => return Ok(Carried::Later(reply)),
                };
                match read_whole(ctx, &path, Writers::Allowed)? {
                    Ok(Started::Missing) => Got::Missing,
                    Ok(Started::Reading(io, file)) => {
                        ctx.dll_mut().font_reads.insert(io, Reading { resume: keep.resume(), file, path: path.folded(), data: None });
                        return Ok(Carried::Later(Reply::Block(Pending::Whole { io, file, reader: Whole::Leaf(Dll::Gdi32), answer: None })));
                    }
                    Ok(Started::Empty) => return Err(unsupported(api, Gdi32Case::EmptyFontFile)),
                    Err(Unstarted::NoDirectory | Unstarted::Unopenable | Unstarted::Shared | Unstarted::TooLarge | Unstarted::NoResources) => return Err(unsupported(api, Gdi32Case::UnopenableFontFile)),
                }
            }
            Wanted::Finish { file, read } => {
                let (_, core, env) = ctx.parts();
                core.files.finish_reading(file, read, env.host);
                Got::Done
            }
        };
        Ok(Carried::Now(got, keep))
    }

    fn received(arrived: Arrived<'_>) -> Result<Got, End> {
        let wrong = || state("フォントのファイルの読み込みを待つ続きに、違う知らせが届いた");
        let Arrived::Returned(_, blocks) = arrived else { return Err(wrong()) };
        let (Some(data), Some(file), Some(path)) = (blocks.first(), blocks.get(1), blocks.get(2)) else { return Err(wrong()) };
        let file = sake_save::read(file).map_err(|_| state("読んだファイルの番号が読めない"))?;
        let path = sake_save::read(path).map_err(|_| state("読んだファイルの道筋が読めない"))?;
        Ok(Got::Read { path, file, data: data.clone() })
    }
}

/// 登録のファイルの読み込みが終端した。中身を覚える。
///
/// # 契約
/// - 拒む: 覚えていない要求、表に無いファイルは `End`。失敗か取消の終端と、読む途中で変わったファイルは登録の関数の `Unsupported`
/// - 後: 中身を覚えた。続きは待ちが解けてから進める @test(sake::guests japan::fontfilew::the_japanese_host_matches_windows)
pub(crate) fn settled(ctx: &mut Ctx<'_, '_, Gdi>, Finished { io, file, outcome, data }: Finished<'_>) -> Result<Answered, End> {
    let expected = ctx.core().files.length(file).ok_or(state("読んでいるフォントのファイルが表に無い"))?;
    let reading = ctx.dll_mut().font_reads.get_mut(&io).ok_or(state("登録の無いフォントのファイルの読み込み"))?;
    let api = reading.resume.api();
    reading.data = Some(whole_bytes(outcome, expected, data)?.ok_or_else(|| unsupported(api, Gdi32Case::FontFileReadFailed))?.to_vec());
    Ok(Answered { value: 0, error: WinError::SUCCESS })
}

impl Reading {
    /// 続きと、それへ渡す中身とファイルの番号と道筋。
    ///
    /// # 契約
    /// - 拒む: 読み終えていなければ `End`
    /// - 後: 中身と番号と道筋の組 @test(sake::guests japan::fontfilew::the_japanese_host_matches_windows)
    pub(crate) fn arrived(self) -> Result<(Resume, [Vec<u8>; 3]), End> {
        let data = self.data.ok_or(state("読み終えていないフォントのファイルの待ちが解けた"))?;
        Ok((self.resume, [data, sake_save::write(&self.file), sake_save::write(&self.path)]))
    }
}
