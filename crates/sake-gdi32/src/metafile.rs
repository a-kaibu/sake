//! メタファイル (WMF と EMF): 表と、ファイルを扱う頼み ([`Wanted`]) の運び方。
//!
//! メタファイルの DC に記録できるのは MoveToEx と LineTo ([`sake_gdi32_core::metafile`])。描く先の DC を受け取る他の関数は、実行の土台が
//! この DC を断る ([`sake::win::args::FromArg::drawing_dc`])。

use std::fmt::Debug;

use sake::end::End;
use sake::guest::Va;
use sake::svc::files::FileKey;
use sake::win::api::{Api, Dll, api, unsupported};
use sake::win::ctx::Ctx;
use sake::win::leaf::Finished;
use sake::win::step::{Arrived, Carried, Carry, Keep, Resume};
use sake::win::{Answered, Pending, Reply, Whole, state};
use sake_gdi32_core::metafile::bits;
use sake_gdi32_core::metafile::calls as reads;
use sake_gdi32_core::metafile::contents;
use sake_gdi32_core::metafile::playing::onto;
use sake_kernel32_core::word::Word;
use sake_winapi::args::Hdc;
use sake_gdi32_core::metafile::making::{Close, CreateEnhMetaFile, CreateMetaFile, Delete, Files, Got, Making, Wanted};
use sake_geom::Size;
use sake_winapi::encoding::Encoding;
use sake_kernel32::output::{self, Created};
use sake_save::Save;
use sake_winapi::error::WinError;

use crate::cases::Gdi32Case;
use crate::{Gdi, Hgdi, Object, Surface};

pub(crate) static APIS: [Api; 20] = [
    api!(Gdi32, "PlayMetaFile", narrow pure(replaying) onto::play_meta_file),
    api!(Gdi32, "SetMetaFileBitsEx", narrow pure(holding) bits::set_meta_file_bits_ex),
    api!(Gdi32, "CloseEnhMetaFile", narrow step(making) Close<true>),
    api!(Gdi32, "CloseMetaFile", narrow step(making) Close<false>),
    api!(Gdi32, "CreateEnhMetaFileA", narrow step(making) CreateEnhMetaFile<false>),
    api!(Gdi32, "CreateEnhMetaFileW", narrow step(making) CreateEnhMetaFile<true>),
    api!(Gdi32, "CreateMetaFileA", narrow step(making) CreateMetaFile<false>),
    api!(Gdi32, "CreateMetaFileW", narrow step(making) CreateMetaFile<true>),
    api!(Gdi32, "CopyEnhMetaFileA", narrow pure(copying) contents::copy_enh_meta_file),
    api!(Gdi32, "CopyEnhMetaFileW", narrow pure(copying) contents::copy_enh_meta_file),
    api!(Gdi32, "CopyMetaFileW", narrow pure(copying) contents::copy_meta_file),
    api!(Gdi32, "GetEnhMetaFileDescriptionA", narrow pure(telling) contents::get_enh_meta_file_description_a),
    api!(Gdi32, "GetEnhMetaFileDescriptionW", narrow pure(telling) contents::get_enh_meta_file_description_w),
    api!(Gdi32, "GetEnhMetaFilePaletteEntries", narrow pure(reading) contents::get_enh_meta_file_palette_entries),
    api!(Gdi32, "SetEnhMetaFileBits", narrow pure(holding) contents::set_enh_meta_file_bits),
    api!(Gdi32, "DeleteEnhMetaFile", narrow step(making) Delete<true>),
    api!(Gdi32, "DeleteMetaFile", narrow step(making) Delete<false>),
    api!(Gdi32, "GetEnhMetaFileBits", narrow pure(reading) reads::get_enh_meta_file_bits),
    api!(Gdi32, "GetEnhMetaFileHeader", narrow pure(reading) reads::get_enh_meta_file_header),
    api!(Gdi32, "GetMetaFileBitsEx", narrow pure(reading) reads::get_meta_file_bits_ex),
];

pub use sake_gdi32_core::metafile::{Format, Metafile, Recording};

/// ハンドル `handle` がメタファイルの DC なら、その中身。
pub(crate) fn recording_mut(gdi: &mut Gdi, handle: u32) -> Option<&mut Recording> {
    match gdi.get_mut(Hgdi(handle)) {
        Some(Object::MetaDc(recording)) => Some(recording),
        _ => None,
    }
}

/// メタファイルの DC `dc` の形。メタファイルの DC でなければ `None`。
pub(crate) fn recording_format(gdi: &Gdi, dc: u32) -> Option<Format> {
    match gdi.get(Hgdi(dc)) {
        Some(Object::MetaDc(recording)) => Some(recording.format()),
        _ => None,
    }
}

/// メタファイルを作る関数の借りる状態。
fn making<'a>(ctx: &'a mut Ctx<'_, '_, Gdi>) -> Making<'a> {
    let (process, code_page) = (ctx.core().process, ctx.core().code_page);
    let (width, height) = ctx.dll().windows.screen().size();
    let (gdi, _, core, env) = ctx.layers();
    Making { files: gdi, recording: &mut core.recording_dcs, screen: Size { width, height }, code_page, guest: sake::win::step::Guest::new(env, process) }
}

impl Files for Gdi {
    fn is_object(&self, handle: Hgdi) -> bool {
        self.get(handle).is_some()
    }

    fn surface(&self, handle: Hgdi) -> Option<Surface> {
        self.dc_ref(handle).map(sake_gdi32_core::state::DcState::surface)
    }

    fn add_dc(&mut self, recording: Recording) -> Option<Hgdi> {
        self.insert(Object::MetaDc(Box::new(recording)))
    }

    fn take_dc(&mut self, dc: Hgdi, format: Format) -> Option<Vec<u8>> {
        let bytes = match self.get(dc) {
            Some(Object::MetaDc(recording)) if recording.format() == format => recording.bytes(),
            _ => return None,
        };
        self.remove(dc);
        Some(bytes)
    }

    fn add_metafile(&mut self, metafile: Metafile) -> Option<Hgdi> {
        self.insert(Object::Metafile(metafile))
    }

    fn remove_metafile(&mut self, handle: Hgdi, format: Format) -> bool {
        if !matches!(self.get(handle), Some(Object::Metafile(held)) if held.format == format) {
            return false;
        }
        self.remove(handle);
        true
    }

    fn hold(&mut self, owner: Hgdi, file: FileKey) {
        self.meta_files.insert(owner, file);
    }

    fn release(&mut self, owner: Hgdi) -> Option<FileKey> {
        self.meta_files.remove(&owner)
    }
}

/// 閉じるメタファイルのファイルへの書き込みを待つ呼び出し。
#[derive(Clone, Debug, Save)]
pub(crate) struct Writing {
    /// 書き終えたら進める続き。
    resume: Resume,
    /// 書くバイト数。
    len: u32,
    /// 書き終えて開き直したファイル。
    held: Option<FileKey>,
}

/// 名前の引数のファイルを作り直して開く。
fn open(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, name: Va, (wide, format): (bool, Format)) -> Result<Result<Got, Reply>, End> {
    let chars = if wide { Encoding::Wide } else { Encoding::Ansi };
    // WMF は、他が読む共有で開いているファイルを共有なしでなく作り直すが、そのときの GDI の共有は測っていない。
    if format == Format::Windows && output::held_by_reader(ctx, api, chars, name)? {
        return Err(unsupported(api, Gdi32Case::MetafileHeldElsewhere));
    }
    Ok(match output::create_output(ctx, api, chars, name)? {
        Created::File(file) => Ok(Got::Opened(file)),
        Created::Failed => Ok(Got::Failed),
        Created::Raised(reply) => Err(reply),
        Created::NotAFile => return Err(unsupported(api, Gdi32Case::MetafileOnDevice)),
    })
}

impl Carry<Gdi> for Wanted {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, Gdi>, keep: Keep<N>) -> Result<Carried<Got, N>, End> {
        let api = keep.api();
        let got = match self {
            Wanted::Open { name, wide, format } => match open(ctx, api, Va::new(name.get()), (wide, format))? {
                Ok(got) => got,
                Err(reply) => return Ok(Carried::Later(reply)),
            },
            Wanted::Write { file, bytes } => {
                let len = sake_num::Clamped::clamped(bytes.len());
                let Some(io) = output::write_output(ctx, file, bytes)? else { return Err(unsupported(api, Gdi32Case::MetafileNotWritten)) };
                ctx.dll_mut().meta_writes.insert(io, Writing { resume: keep.resume(), len, held: None });
                return Ok(Carried::Later(Reply::Block(Pending::Whole { io, file, reader: Whole::Leaf(Dll::Gdi32), answer: None })));
            }
            Wanted::Release(file) => {
                output::release_output(ctx, file);
                Got::Released
            }
        };
        Ok(Carried::Now(got, keep))
    }

    fn received(arrived: Arrived<'_>) -> Result<Got, End> {
        let wrong = || state("ファイルの書き込みを待つ続きに、違う知らせが届いた");
        let Arrived::Returned(_, blocks) = arrived else { return Err(wrong()) };
        let file = sake_save::read(blocks.first().ok_or_else(wrong)?).map_err(|_| state("書いたファイルの番号が読めない"))?;
        Ok(Got::Written(file))
    }
}

/// 閉じるメタファイルの書き込みが終端した。ファイルを読むだけで開き直して覚える。
///
/// # 契約
/// - 拒む: 覚えていない要求は `End`。失敗か取消の終端と短い書き込みは閉じた関数の `Unsupported`
/// - 後: 開き直したファイルを覚えた。続きは待ちが解けてから進める @test(sake::guests gdimetafile::the_default_host_matches_windows)
pub(crate) fn settled(ctx: &mut Ctx<'_, '_, Gdi>, Finished { io, file, outcome, .. }: Finished<'_>) -> Result<Answered, End> {
    let writing = ctx.dll().meta_writes.get(&io).ok_or(state("登録の無いメタファイルの書き込み"))?;
    let (api, len) = (writing.resume.api(), u64::from(writing.len));
    if outcome != (kome::IoOutcome::Done { transferred: len }) {
        return Err(unsupported(api, Gdi32Case::MetafileNotWritten));
    }
    let held = output::finish_output(ctx, api, file, len)?;
    let writing = ctx.dll_mut().meta_writes.get_mut(&io).ok_or(state("登録の無いメタファイルの書き込み"))?;
    writing.held = Some(held);
    Ok(Answered { value: 0, error: WinError::SUCCESS })
}

impl Writing {
    /// 続きと、それへ渡すファイルの番号。
    ///
    /// # 契約
    /// - 拒む: 書き終えていなければ `End`
    /// - 後: 番号の組 @test(sake::guests gdimetafile::the_default_host_matches_windows)
    pub(crate) fn arrived(self) -> Result<(Resume, [Vec<u8>; 1]), End> {
        let held = self.held.ok_or(state("書き終えていないファイルの待ちが解けた"))?;
        Ok((self.resume, [sake_save::write(&held)]))
    }
}


/// 説明を読む関数の借りる状態。
fn telling<'a>(ctx: &'a mut Ctx<'_, '_, Gdi>) -> contents::Telling<'a> {
    let code_page = ctx.core().code_page;
    contents::Telling { reading: reading(ctx), code_page }
}

/// メタファイルを写す関数の借りる状態。
fn copying<'a>(ctx: &'a mut Ctx<'_, '_, Gdi>) -> contents::Copying<'a> {
    contents::Copying { shelf: ctx.layers().0 }
}

/// メタファイルを読む関数の借りる状態。
fn reading<'a>(ctx: &'a mut Ctx<'_, '_, Gdi>) -> reads::Reading<'a> {
    let process = ctx.core().process;
    let (gdi, _, _, env) = ctx.layers();
    reads::Reading { table: gdi, guest: sake::win::step::Guest::new(env, process) }
}

impl reads::Table for Gdi {
    fn metafile(&self, handle: Hgdi) -> Option<&Metafile> {
        match self.get(handle) {
            Some(Object::Metafile(held)) => Some(held),
            _ => None,
        }
    }
}

/// `SetMetaFileBitsEx` の借りる状態。
fn holding<'a>(ctx: &'a mut Ctx<'_, '_, Gdi>) -> bits::Holding<'a> {
    let process = ctx.core().process;
    let (gdi, _, _, env) = ctx.layers();
    bits::Holding { files: gdi, guest: sake::win::step::Guest::new(env, process) }
}

/// `PlayMetaFile` の借りる状態。描く DC は呼び出しの引数で決まる。
fn replaying<'a>(ctx: &'a mut Ctx<'_, '_, Gdi>) -> onto::Onto<'a> {
    let pixels = crate::mapping::bits(ctx);
    let word = if ctx.view().is_wide() { Word::Wide } else { Word::Narrow };
    let (width, height) = ctx.dll().windows.screen().size();
    let process = ctx.core().process;
    let (gdi, _, _, env) = ctx.layers();
    onto::Onto { desk: gdi, dc: Hdc(0), bits: pixels, width: word, screen: Size { width, height }, guest: sake::win::step::Guest::new(env, process) }
}

impl onto::Desk for Gdi {
    fn saved_depth(&mut self, dc: Hgdi) -> Option<usize> {
        self.dc_object_mut(dc).map(|held| held.depth())
    }
}
