//! 像の写像 (`SEC_IMAGE`): 読んだ PE のファイルを、基底へ再配置した内容の写像にする。

use sake_kernel32_core::mapping::table::ImagePages;
use sake_kernel32_core::mapping::{New, create, refused};
use sake_kernel32_core::sync::SectionProtect;
use sake_pe::{Feature, Image, PageRights, PeError, Width};
use sake_winapi::step::{Answer, Halt};

use super::sections;
use crate::end::Broken;
use crate::host::FoldedPath;
use crate::win::cases::Kernel32Case;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::kernel32::{Kernel32, needs};
use crate::win::step::stopped;
use crate::win::word::Word;

/// 写像の表が食い違った (内部の障害)。
const fn broken(what: &'static str) -> Halt {
    Halt::Broken(Broken::State(what))
}

/// 読んだ中身 `file` (道筋 `path`) の像の写像を作り、ハンドルと最後のエラー 0 を返す。PE でないファイルは 0 と
/// ERROR_BAD_EXE_FORMAT (guest/imageview.golden の text)。
///
/// # Errors
/// 測っていない像、置ける所が無い、実体を作れない、鍵かハンドルが尽きた。
pub(super) fn placed(ctx: &mut Ctx<'_, '_, Kernel32>, file: &[u8], path: Option<FoldedPath>) -> Result<Answer, Halt> {
    let path = path.ok_or(broken("像の写像の道筋が無い"))?;
    if !file.starts_with(b"MZ") {
        return Ok(Answer::fail(WinError::BAD_EXE_FORMAT, 0));
    }
    let unmeasured = || refused(Kernel32Case::UnmeasuredImageMapping);
    if sake_pe::has_shared_section(file) != Some(false) {
        return Err(unmeasured());
    }
    match sake_pe::parse_mapped::<u32>(file) {
        Ok(image) => recorded(ctx, image, path),
        Err(PeError::Unsupported(Feature::Machine(_))) if needs::word(ctx) == Word::Wide => {
            let image = sake_pe::parse_mapped::<u64>(file).map_err(|_| unmeasured())?;
            recorded(ctx, image, path)
        }
        Err(_) => Err(unmeasured()),
    }
}

/// 像を基底へ再配置して、写像の表に入れる。
fn recorded<A: Width>(ctx: &mut Ctx<'_, '_, Kernel32>, image: Image<A>, path: FoldedPath) -> Result<Answer, Halt> {
    let known = ctx.dll().mappings.image_base(&path);
    let process = ctx.process();
    let (base, contents, pages) = crate::load::section_image(ctx.env(), process, image, known).map_err(stopped)?;
    let len = u32::try_from(contents.len()).map_err(|_| broken("像の大きさ"))?;
    let space = sections(ctx);
    let Some(backing) = space.allot(len)? else { return Err(refused(Kernel32Case::FileMappingOutOfResources)) };
    if !space.fill(backing, 0, &contents) {
        return Err(broken("像の実体へ書けない"));
    }
    let (handle, key) = create::publish(space, New { backing, len, protect: SectionProtect::ReadOnly, reserve: false }, None)?;
    let section = ctx.dll_mut().mappings.get_mut(key).ok_or(broken("作った写像が無い"))?;
    section.file = Some(path.clone());
    section.image = Some(ImagePages { base, pages: pages.into_iter().map(|page| page.map(PageRights::of)).collect() });
    ctx.parts().1.files.image(key.number(), path.clone());
    ctx.dll_mut().mappings.remember_base(path, base);
    Ok(Answer::fail(WinError::SUCCESS, handle.0))
}
