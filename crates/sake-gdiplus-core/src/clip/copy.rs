//! `GdipGetClip`、`GdipSetClipGraphics`、`GdipSetClipHrgn`。
//!
//! 切り抜きは装置の画素で写し、領域へは描く先の今の変換で戻す (guest/gdipgclp.golden)。

use sake_gdi32_core::dc::Hgdi;
use sake_gdi32_core::regions::Regions;
use sake_gdiplus_rules::clip::{Area, Block, bounds_of, covering};
use sake_gdiplus_rules::graphics::Graphics;
use sake_gdiplus_rules::region::Region;
use sake_gdiplus_rules::status::Status;
use sake_ordered::BTreeMap;
use sake_winapi::args::{EnumNumber, GpGraphics, GpRegion, Hrgn};
use sake_winapi::step::{Answer, Halt};

use super::calls::{asked, reclip, unshifted};
use crate::cases::GdiplusCase;
use crate::objects::{answer, held_mut};

/// 切り抜きを写す関数が借りる状態。
pub struct State<'a> {
    /// 描く先の表。
    pub graphics: &'a mut BTreeMap<u32, Graphics>,
    /// GDI+ の領域の表。
    pub regions: &'a mut BTreeMap<u32, Region>,
    /// GDI の領域の表。
    pub gdi: &'a dyn Regions,
}

fn refused() -> Halt {
    Halt::Refused(GdiplusCase::UnmeasuredClip.into())
}

/// `GdipGetClip(描く先, 領域)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`、半画素ずらす設定は `ShiftedPixels`、回転か傾きのある変換の下の限りのある切り抜きと、両方が NULL の呼び出しは `UnmeasuredClip`
/// - 後: 描く先だけが NULL なら ObjectBusy、領域だけが NULL なら InvalidParameter、他は領域を切り抜きにして Ok @test(sake::guests gdipgclp::the_default_host_matches_windows)
pub fn get_clip(state: State<'_>, (graphics, region): (GpGraphics, GpRegion)) -> Result<Answer, Halt> {
    match (graphics.0, region.0) {
        (0, 0) => return Err(refused()),
        (0, _) => return Ok(answer(Status::ObjectBusy)),
        (_, 0) => return Ok(answer(Status::InvalidParameter)),
        _ => {}
    }
    let settings = match unshifted(state.graphics, graphics.0)? {
        Ok(settings) => settings,
        Err(status) => return Ok(answer(status)),
    };
    let clip = &settings.clip;
    let made = if clip.is_everything() {
        Region::Everything
    } else {
        let (world, dots) = (settings.placing(), settings.page.dots());
        let rects = clip.blocks().iter().map(|&block: &Block| bounds_of(Some(block), &world, dots).ok_or_else(refused));
        Region::Rects(rects.collect::<Result<_, _>>()?)
    };
    match held_mut(state.regions, region.0)? {
        Ok(found) => {
            *found = made;
            Ok(answer(Status::Ok))
        }
        Err(status) => Ok(answer(status)),
    }
}

/// `GdipSetClipGraphics(描く先, 元の描く先, 組み合わせ方)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`、半画素ずらす設定は `ShiftedPixels`、入れ物の中の元の描く先は `UnmeasuredClip`
/// - 後: どちらかが NULL か組み合わせ方が 6 以上なら InvalidParameter、同じ描く先なら ObjectBusy、他は元の切り抜きを装置の画素のまま合わせて Ok @test(sake::guests gdipgclp::the_default_host_matches_windows)
pub fn set_clip_graphics(state: State<'_>, (graphics, from, mode): (GpGraphics, GpGraphics, EnumNumber)) -> Result<Answer, Halt> {
    let Some(how) = asked(graphics, from.0, mode) else { return Ok(answer(Status::InvalidParameter)) };
    let source = match unshifted(state.graphics, from.0)? {
        Ok(settings) => settings,
        Err(status) => return Ok(answer(status)),
    };
    if graphics.0 == from.0 {
        return Ok(answer(Status::ObjectBusy));
    }
    if !source.outer.is_everything() {
        return Err(refused());
    }
    reclip(state.graphics, graphics.0, |settings| {
        if settings.shifted() {
            return Err(Halt::Refused(GdiplusCase::ShiftedPixels.into()));
        }
        Ok(settings.clip.combined(&source.clip, how))
    })
}

/// `GdipSetClipHrgn(描く先, HRGN, 組み合わせ方)`。HRGN の長方形は装置の画素で、変換を受けない。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`、半画素ずらす設定は `ShiftedPixels`、領域でない HRGN は `UnmeasuredClip`
/// - 後: 描く先か HRGN が NULL か組み合わせ方が 6 以上なら InvalidParameter、他は合わせて Ok @test(sake::guests gdipgclp::the_default_host_matches_windows)
pub fn set_clip_hrgn(state: State<'_>, (graphics, region, mode): (GpGraphics, Hrgn, EnumNumber)) -> Result<Answer, Halt> {
    let Some(how) = asked(graphics, region.0, mode) else { return Ok(answer(Status::InvalidParameter)) };
    let found = state.gdi.region(Hgdi(region.0)).ok_or_else(refused)?;
    let rects: Vec<[i64; 4]> = found.points().areas().iter().map(|area| [area.left, area.top, area.right, area.bottom]).collect();
    let copied: Area = covering(&rects);
    reclip(state.graphics, graphics.0, |settings| {
        if settings.shifted() {
            return Err(Halt::Refused(GdiplusCase::ShiftedPixels.into()));
        }
        Ok(settings.clip.combined(&copied, how))
    })
}
