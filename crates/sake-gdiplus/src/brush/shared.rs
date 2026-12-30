//! 絵の筆の画素を分け合う・手放すことのある、筆の写しと削除。

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::args::GpBrush;
use sake::win::ctx::Ctx;

use crate::Gdiplus;
use crate::brush::Brush;
use crate::image::{leave_image, share_image};
use crate::objects;
use crate::status::Answer;

/// `GdipCloneBrush(筆, 出力先)`。
///
/// # 契約
/// - 拒む: [`objects::held_object`] の拒むもの、番号が尽きれば `End`
/// - 後: 筆か出力先が NULL なら InvalidParameter で出力先に触れない。他は同じ新しい筆 ([`Brush::copied`]) のポインタを書いて Ok。絵の筆は、絵の画素を分け合う @test(sake::guests gdipbrush::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpBrush, Va)) -> Result<Reply, End>)]
pub(super) fn clone_brush(ctx: &mut Ctx<'_, '_, Gdiplus>, (brush, out): (GpBrush, Va)) -> Result<Reply, End> {
    const API: &str = "GdipCloneBrush";
    match objects::held_for_output::<Brush>(ctx, API, brush.0, out)? {
        Ok(brush) => {
            if let Brush::Texture(texture) = &brush {
                share_image(ctx, texture.image)?;
            }
            objects::give_object(ctx, API, brush.copied(), out)
        }
        Err(status) => Ok(status.reply()),
    }
}

/// `GdipDeleteBrush(筆)`。
///
/// # 契約
/// - 拒む: [`objects::held_object`] と [`leave_image`] の拒むもの
/// - 後: 筆が NULL なら InvalidParameter、他は筆を (絵の筆なら絵も) 消して Ok @test(sake::guests gdipbrush::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpBrush,)) -> Result<Reply, End>)]
pub(super) fn delete_brush(ctx: &mut Ctx<'_, '_, Gdiplus>, (brush,): (GpBrush,)) -> Result<Reply, End> {
    const API: &str = "GdipDeleteBrush";
    match objects::held_object::<Brush>(ctx, API, brush.0)? {
        Ok(Brush::Texture(texture)) => leave_image(ctx, texture.image)?,
        Ok(Brush::Solid { .. } | Brush::Hatch { .. } | Brush::Line(_) | Brush::PathGradient(_)) => {}
        Err(status) => return Ok(status.reply()),
    }
    objects::discard_object::<Brush>(ctx, API, brush.0)
}
