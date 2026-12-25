//! 絵の長方形を、筆の持つ新しい絵へ写す。

use crate::end::End;
use crate::win::Reply;
use crate::win::ctx::Ctx;
use crate::win::gdiplus::Gdiplus;
use crate::win::gdiplus::image::Image;
use crate::win::gdiplus::image::convert::Way;
use crate::win::gdiplus::image::format::PixelFormat;
use crate::win::gdiplus::image::lock::inside;
use crate::win::gdiplus::image::palette::Palette;
use crate::win::gdiplus::image::sheet::{self, Loan};
use crate::win::gdiplus::image::turn::{self, Side};

/// ポインタ `handle` の絵の長方形 `area` (左, 上, 幅, 高さ。無ければ全体) を、不透明度を掛けた 32 ビットの色で写した新しい絵。
///
/// # 契約
/// - 拒む: [`sheet::held_sheet`]・[`sheet::add_sheet`]・[`turn::turn_area`] の拒むもの
/// - 後: 絵が NULL なら InvalidParameter。長方形が空か絵の外に出るか、絵の並びが変換できないか、写しを確保できなければ `None`。他は元の絵と画素を分け合わない絵で、元の絵は貸し出していてもよい @test(sake::guests gdiptex::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 画素を写す途中で止まる
///
/// 篩型で絞らない: ポインタと長方形はゲストの値でどの値でも
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, &str, (u32, Option<[u32; 4]>)) -> Result<Result<Option<Image>, Reply>, End>)]
pub(in crate::win::gdiplus) fn cut_image(ctx: &mut Ctx<'_, '_, Gdiplus>, api: &'static str, (handle, area): (u32, Option<[u32; 4]>)) -> Result<Result<Option<Image>, Reply>, End> {
    let (plane, palette) = match sheet::held_sheet(ctx, api, handle)? {
        Ok(sheet) => (sheet.plane, sheet.palette.clone()),
        Err(status) => return Ok(Err(status.reply())),
    };
    let Some((Loan { x, y, height }, width)) = inside(&plane, area.unwrap_or([0, 0, plane.width, plane.height])) else {
        return Ok(Ok(None));
    };
    let Some(copy) = sheet::fresh_plane(ctx, PixelFormat::Pargb32, (width, height))? else { return Ok(Ok(None)) };
    let sheet = sheet::add_sheet(ctx, api, (copy, Palette::default(), true))?;
    let sides = (&Side { plane, corner: (x, y), palette }, &Side { plane: copy, corner: (0, 0), palette: Palette::default() });
    let answer = match turn::turn_area(ctx, Way::Read, sides, (width, height))? {
        Ok(true) => return Ok(Ok(Some(Image { sheet }))),
        Ok(false) => Ok(None),
        Err(reply) => Err(reply),
    };
    sheet::leave_sheet(ctx, sheet)?;
    Ok(answer)
}
