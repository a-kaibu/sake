//! 絵のパレットを替える関数。

use super::*;
use sake_gdiplus_rules::pixel::palette::Palette;

/// `GdipSetImagePalette(絵, パレット)`。
///
/// # 契約
/// - 拒む: [`sheet::sole_sheet`] の拒むもの、kome の失敗なら `End`
/// - 後: 絵かパレットが NULL か、色の数が 1 から 256 でなければ InvalidParameter。他は [`sheet::sole_sheet`] で画素を分け、色の並びと色の数を照らさず、貸し出していても替えて Ok @test(sake::guests gdipbmp::the_default_host_matches_windows) @test(sake::guests gdipshare::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpImage, Va)) -> Result<Reply, End>)]
pub(super) fn set_palette(ctx: &mut Ctx<'_, '_, Gdiplus>, (image, palette): (GpImage, Va)) -> Result<Reply, End> {
    const API: &str = "GdipSetImagePalette";
    if image.0 == 0 || palette.get() == 0 {
        return Ok(Status::InvalidParameter.reply());
    }
    let [flags, count] = match ctx.read_or_raise::<[u32; 2]>(palette)? {
        Ok(words) => words,
        Err(reply) => return Ok(reply),
    };
    if !(1..=MOST_COLORS).contains(&count) {
        return Ok(Status::InvalidParameter.reply());
    }
    let colors = match objects::read_rows::<1>(ctx, API, (palette.wrapping_add(8), host_len(count)))? {
        Ok(rows) => rows.as_flattened().to_vec(),
        Err(reply) => return Ok(reply),
    };
    let key = match sheet::sole_sheet(ctx, API, image.0)? {
        Ok(key) => key,
        Err(reply) => return Ok(reply),
    };
    sheet::sheet_mut(ctx, key)?.palette = Palette { flags, colors };
    Ok(Status::Ok.reply())
}
