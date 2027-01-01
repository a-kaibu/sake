//! 像の写像 (`SEC_IMAGE`): 読んだ PE のファイルを、基底へ再配置した内容の写像にする。

use sake::end::End;
use sake::host::FoldedPath;
use sake::pe::{Feature, Image, PageRights, PeError, Width};
use sake::win::api::unsupported;
use sake::win::cases::Kernel32Case;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::kernel32::mapping::sections;
use sake::win::kernel32::mapping::table::ImagePages;
use sake::win::kernel32::{Kernel32, needs};
use sake::win::step::ended;
use sake::win::word::Word;
use sake::win::{Answered, state};
use sake_kernel32_core::mapping::{New, create};
use sake_kernel32_core::sync::SectionProtect;

/// 読んだ中身 `file` (道筋 `path`) の像の写像を作り、ハンドルと最後のエラー 0 を返す。PE でないファイルは 0 と
/// ERROR_BAD_EXE_FORMAT (guest/imageview.golden の text)。
///
/// # Errors
/// 測っていない像、置ける所が無い、実体を作れない、鍵かハンドルが尽きた。
pub(super) fn placed(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, file: &[u8], path: Option<FoldedPath>) -> Result<Answered, End> {
    let path = path.ok_or(state("像の写像の道筋が無い"))?;
    if !file.starts_with(b"MZ") {
        return Ok(Answered { value: 0, error: WinError::BAD_EXE_FORMAT });
    }
    let unmeasured = || unsupported(api, Kernel32Case::UnmeasuredImageMapping);
    if sake::pe::has_shared_section(file) != Some(false) {
        return Err(unmeasured());
    }
    match sake::pe::parse_mapped::<u32>(file) {
        Ok(image) => recorded(ctx, api, image, path),
        Err(PeError::Unsupported(Feature::Machine(_))) if needs::word(ctx) == Word::Wide => {
            let image = sake::pe::parse_mapped::<u64>(file).map_err(|_| unmeasured())?;
            recorded(ctx, api, image, path)
        }
        Err(_) => Err(unmeasured()),
    }
}

/// 像を基底へ再配置して、写像の表に入れる。
fn recorded<A: Width>(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, image: Image<A>, path: FoldedPath) -> Result<Answered, End> {
    let known = ctx.dll().mappings.image_bases.get(&path).copied();
    let process = ctx.process();
    let (base, contents, pages) = sake::load::section_image(ctx.env(), process, image, known)?;
    let len = u32::try_from(contents.len()).map_err(|_| state("像の大きさ"))?;
    let stop = |halt| ended(api, halt);
    let space = sections(ctx);
    let Some(backing) = space.allot(len).map_err(stop)? else { return Err(unsupported(api, Kernel32Case::FileMappingOutOfResources)) };
    if !space.fill(backing, 0, &contents) {
        return Err(state("像の実体へ書けない"));
    }
    let (handle, key) = create::publish(space, New { backing, len, protect: SectionProtect::ReadOnly, reserve: false }, None).map_err(stop)?;
    let section = ctx.dll_mut().mappings.get_mut(key).ok_or(state("作った写像が無い"))?;
    section.file = Some(path.clone());
    section.image = Some(ImagePages { base, pages: pages.into_iter().map(|page| page.map(PageRights::of)).collect() });
    ctx.parts().1.files.image(key.number(), path.clone());
    ctx.dll_mut().mappings.image_bases.insert(path, base);
    Ok(Answered { value: handle.0, error: WinError::SUCCESS })
}
