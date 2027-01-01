//! モジュールをデータとして読み込む (LOAD_LIBRARY_AS_DATAFILE・LOAD_LIBRARY_AS_DATAFILE_EXCLUSIVE)。Windows 実機
//! (guest/datafile.golden) はファイルの中身をそのまま写像にして、基底に印を足したハンドルを返す。呼ぶ度に別の写像になり、
//! モジュールの名前では引けない。EXCLUSIVE は読み込んでいる間、他の書き込みの開き方を断る。

use sake::end::End;
use sake::win::api::unsupported;
use sake::win::cases::Kernel32Case;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::handles::Handle;
use sake::win::kernel32::Kernel32;
use sake::win::kernel32::file::{Started, Unstarted, Writers, read_whole};
use sake::win::kernel32::mapping::backed::{Purpose, SectionRead};
use sake::win::kernel32::mapping::{SectionKey, sections};
use sake::win::leaf::called;
use sake::win::resources::Datafile;
use sake::win::step::ended;
use sake::win::{Answered, Pending, Reply, Whole, state};
use sake_geom::Span;
use sake_kernel32_core::mapping::calls;
use sake_kernel32_core::sync::SectionProtect;
use sake::host::{FoldedPath, HostPath};
use sake::guest::Va;

/// ファイル `path` をデータとして読み込み始める。
///
/// # 契約
/// - 拒む: 空のファイル、開けないか共有できないファイル、4 GiB を超えるファイルは `Unsupported`
/// - 後: 無いファイル (無いディレクトリの中も) は NULL と ERROR_FILE_NOT_FOUND。他は中身の読み込みを出してスレッドを待たせ、[`placed`] が答える @test(sake::guests datafile::the_default_host_matches_windows) @test(sake::guests loadex::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — ファイルを開いた後で止まる
pub(super) fn start(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, path: &HostPath, writers: Writers) -> Result<Reply, End> {
    let (io, file) = match read_whole(ctx, path, writers)? {
        Ok(Started::Reading(io, file)) => (io, file),
        Ok(Started::Missing) | Err(Unstarted::NoDirectory) => return ctx.fail(WinError::FILE_NOT_FOUND, 0),
        Ok(Started::Empty) => return Err(unsupported(api, Kernel32Case::DatafileNotImage)),
        Err(Unstarted::Shared | Unstarted::Unopenable | Unstarted::TooLarge | Unstarted::NoResources) => return Err(unsupported(api, Kernel32Case::DatafileUnopenable)),
    };
    let len = ctx.core().files.length(file).and_then(|len| u32::try_from(len).ok()).ok_or(state("読むファイルの長さが無い"))?;
    let read = SectionRead { purpose: Purpose::Datafile { exclusive: writers == Writers::Refused }, api: called(crate::TABLES, api)?, path: Some(path.folded()), len, asked: len, protect: SectionProtect::ReadOnly, name: None, writes: Vec::new() };
    ctx.dll_mut().section_reads.insert(io, read);
    Ok(Reply::Block(Pending::Whole { io, file, reader: Whole::Section, answer: None }))
}

/// 中身 `bytes` の資源の表 (在りかはファイルの中の位置)。
///
/// # 契約
/// - 拒む: 読めない PE のファイルは `Unsupported`
/// - 後: [`sake_pe::datafile_resources`] の答え @test(sake::guests datafile::the_default_host_matches_windows)
pub(crate) fn resources(api: &'static str, bytes: &[u8]) -> Result<Option<sake_pe::Resources>, End> {
    sake_pe::datafile_resources(bytes).map_err(|_| unsupported(api, Kernel32Case::DatafileNotImage))
}

/// 中身を入れた写像 (ハンドル `mapping`、鍵 `key`) を置いて、データファイルとして覚える。
///
/// # 契約
/// - 拒む: 置けなければ `Unsupported`
/// - 後: 見え方を置いて写像のハンドルを閉じ、印つきの基底と最後のエラー 0 を返す @test(sake::guests datafile::the_default_host_matches_windows) @test(sake::guests x64datafile::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 見え方を置いた後で止まる
pub(crate) fn placed(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, (mapping, key): (u32, SectionKey), (resources, path, exclusive, len): (Option<sake_pe::Resources>, FoldedPath, bool, u32)) -> Result<Answered, End> {
    let placed = calls::read_view(sections(ctx), Handle(mapping), Span { start: 0, len }).map_err(|halt| ended(api, halt))?;
    let Ok(base) = placed else { return Err(unsupported(api, Kernel32Case::DatafileUnopenable)) };
    ctx.parts().1.handles.remove(Handle(mapping)).ok_or(state("作った写像のハンドルが無い"))?;
    calls::close(sections(ctx), key).map_err(|halt| ended("CloseHandle", halt))?;
    let (_, core, _) = ctx.parts();
    core.files.pin(base, path, exclusive);
    core.datafiles.insert(base, Datafile::hold(resources));
    Ok(Answered { value: sake_kernel32_core::datafile::handle(base), error: WinError::SUCCESS })
}

/// データファイルのハンドル (基底 `base`) を放す (FreeLibrary)。
///
/// # 契約
/// - 後: 覚えていれば見え方と共有の条件を外して TRUE。放した後のハンドルは ERROR_BAD_EXE_FORMAT で FALSE @test(sake::guests datafile::the_default_host_matches_windows)
pub(super) fn free(ctx: &mut Ctx<'_, '_, Kernel32>, base: u32) -> Result<Reply, End> {
    if ctx.parts().1.datafiles.remove(&base).is_none() {
        return ctx.fail(WinError::BAD_EXE_FORMAT, 0);
    }
    calls::unmap_view_of_file(sections(ctx), (Va::new(base),)).map_err(|halt| ended("FreeLibrary", halt))?;
    ctx.parts().1.files.unpin(base);
    Ok(Reply::Return(sake::win::api::TRUE))
}
