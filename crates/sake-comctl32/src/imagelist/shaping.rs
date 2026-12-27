//! 他の部品の絵に使う画像の並びの画像: そのまま描くことと、形 (透けず白くもない画素) を取り出すこと。

use super::drawing::paint_clear;
use super::list_of;
use crate::cases::Comctl32Case;
use crate::{Comctl32, needs};
use sake::end::End;
use sake::win::api::unsupported;
use sake::win::ctx::Ctx;
use sake_comctl32_core::layout::frame;

/// 並び `handle` の `index` 番目の画像を、透ける所を残して DC `dc` の `at` に描く。
///
/// # 契約
/// - 拒む: ImageList_Draw の拒むもの
/// - 後: ILD_TRANSPARENT の ImageList_Draw と同じ @test(sake::guests toolbarpaint::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 描く途中の失敗
pub(crate) fn draw_clear(ctx: &mut Ctx<'_, '_, Comctl32>, api: &'static str, (handle, index): (u32, u32), (dc, at): (u32, (i32, i32))) -> Result<(), End> {
    paint_clear(ctx, api, (handle, index), (dc, at))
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
    let area = [cell.0, cell.1, size.0, size.1];
    let colors = needs::strip_pixels(ctx, api, list.image, area)?;
    let masks = match list.mask {
        Some(mask) => needs::strip_pixels(ctx, api, mask, area)?,
        None => vec![Some(0); colors.len()],
    };
    let covered = colors.iter().zip(masks).map(|(&color, mask)| {
        let solid = mask.is_some_and(|mask| mask.trailing_zeros() >= 24);
        solid && color.is_some_and(|color| color.trailing_ones() < 24)
    });
    Ok((size.0, covered.collect()))
}
