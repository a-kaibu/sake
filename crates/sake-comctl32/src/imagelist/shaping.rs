//! 他の部品の絵に使う画像の並びの画像: そのまま描くことと、形 (透けず白くもない画素) を取り出すこと。

use super::{ink, list_of, lists};
use crate::cases::Comctl32Case;
use crate::{Comctl32, needs};
use sake::end::End;
use sake::win::api::unsupported;
use sake::win::ctx::Ctx;
use sake::win::step::ended;
use sake_comctl32_core::imagelist::drawing::{self, Job, Spot};
use sake_comctl32_core::layout::frame;
use sake_winapi::args::ImageList;
use sake_winapi::step::Step;

/// 並び `handle` の `index` 番目の画像を、透ける所を残して DC `dc` の `at` に描く。
///
/// # 契約
/// - 拒む: ImageList_Draw の拒むもの
/// - 後: ILD_TRANSPARENT の ImageList_Draw と同じ @test(sake::guests toolbarpaint::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 描く途中の失敗
pub(crate) fn draw_clear(ctx: &mut Ctx<'_, '_, Comctl32>, api: &'static str, (handle, index): (u32, u32), (dc, at): (u32, sake_geom::Point<i32>)) -> Result<(), End> {
    let mut step = drawing::begin(&lists(ctx), api, ImageList(handle), Job::clear(index, Spot { dc, at })).map_err(|halt| ended(api, halt))?;
    loop {
        match step {
            Step::Done(answer) => {
                if let Some(error) = answer.error {
                    ctx.set_last_error(error)?;
                }
                return Ok(());
            }
            Step::Ask(request, next) => {
                let told = ink::perform(ctx, request)?;
                step = drawing::advance(lists(ctx), api, next, told).map_err(|halt| ended(api, halt))?;
            }
        }
    }
}

/// 並び `handle` の画像の大きさ: 下の語が幅、上の語が高さ。無い並びは 0。
///
/// # 契約
/// - 後: 大きさの語 @test(sake::guests treeimage::the_default_host_matches_windows)
pub(crate) fn size(ctx: &Ctx<'_, '_, Comctl32>, api: &'static str, handle: u32) -> Result<u32, End> {
    Ok(sake_comctl32_core::tree::images::packed(list_of(ctx, api, handle)?.map(|list| list.size)))
}

/// 並び `handle` に `index` 番目の画像があれば [`draw_clear`] し、無ければ何も描かない。
///
/// # 契約
/// - 拒む: [`draw_clear`] の拒むもの
/// - 後: 範囲の外の番号は何も描かない @test(sake::guests treeimage::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 描く途中の失敗
pub(crate) fn draw_present(ctx: &mut Ctx<'_, '_, Comctl32>, api: &'static str, (handle, index): (u32, u32), (dc, at): (u32, sake_geom::Point<i32>)) -> Result<(), End> {
    if list_of(ctx, api, handle)?.is_some_and(|list| index < list.count) {
        draw_clear(ctx, api, (handle, index), (dc, at))?;
    }
    Ok(())
}

/// 並び `handle` の `index` 番目の画像の、透けず白くもない画素 (幅と、行の順の真偽)。
///
/// # 契約
/// - 拒む: 無い並びか番号、32 ビットでない帯は `End`
/// - 後: マスクが黒で色が白でない画素が真 @test(sake::guests toolbarpaint::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 画素を読むために借りる
pub(crate) fn silhouette(ctx: &mut Ctx<'_, '_, Comctl32>, api: &'static str, (handle, index): (u32, u32)) -> Result<(i32, Vec<bool>), End> {
    let refuse = || unsupported(api, Comctl32Case::ToolbarImages);
    let list = list_of(ctx, api, handle)?.ok_or_else(refuse)?;
    if index >= list.count || needs::strip_depth(ctx, api, list.image)? != sake_gdi32::surface::Depth::Rgb32 {
        return Err(refuse());
    }
    let (cell, size) = frame(index, list.size);
    let area = [cell.x, cell.y, size.width, size.height];
    let colors = needs::strip_pixels(ctx, api, list.image, area)?;
    let masks = match list.mask {
        Some(mask) => Some(needs::strip_pixels(ctx, api, mask, area)?),
        None => None,
    };
    Ok((size.width, drawing::silhouette(&colors, masks.as_deref())))
}
