//! 画像の並びの画像を DC に描く関数。
//!
//! 日本語版の Windows 実機 (comctl32 5.82、guest/imageops.golden・guest/imageextra.golden) で測った決まり:
//! - 背景の色が無ければ、マスクとの論理積の後に画像との論理和で描く (描く先の上の 8 ビットも同じ演算で変わる)。
//!   背景の色があれば、帯の透ける画素をその色にしてから写し、元へ戻す (戻した画素の上の 8 ビットは 0)。
//! - マスクのある並びを前の色なし (CLR_NONE) で混ぜて描くと、背景の色を使わず、一つおきの画素を透けさせる。
//!   透けさせたマスクは、終わりの画像の次の枠に、帯の左上から数えて横と縦の和が奇数の画素を白くして作る。16 ビットの帯は、マスクを描く (ILD_MASK) のでなければ、描く先の画素と混ぜる。
//! - マスクの無い並びはいつもそのまま写す。写す範囲は画像の枠で切らない。
//! - 24・32 ビットの帯を混ぜて描く (ILD_BLEND25・ILD_BLEND50) と、枠の中で横と縦の和が偶数の画素と、帯の外の画素の色が前の色になる。
//!   16 ビット以下の帯では全ての画素が前の色と混ざり (ILD_BLEND50 だけなら半分ずつ、ILD_BLEND25 があれば画像が 3、前の色が 1)、
//!   16 ビットの帯では混ぜた画像が終わりの画像の次の枠に残る。画像の枠かその枠から始まる描く大きさの矩形が帯に入らなければ、混ぜずに黒を描く。
//! - 16 色の帯は色表を混ぜて描く。並びは混ぜた色表を覚え、前の色が前と同じなら割合が違っても作り直さない。始めの色表は、前の色なしの黒。
//! - 背景の色が帯の形式でそのままの色にならなければ、帯を変えずに、透ける画素を背景の色にした写しを描く。

use sake::end::End;
use sake::win::Reply;
use sake::win::api::{Api, FALSE, TRUE, api};
use sake::win::args::{Color, Coord, Extent, Flags, Hdc, ImageList, Index};
use crate::{Comctl32, needs};
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake_gdi32::Hgdi;
use sake_gdi32::draw::{Grain, Place, Share, Side, Stamp};
use sake_gdi32::surface::{Depth, Rgb};

use sake_comctl32_core::layout::{Bench, frame, holds, inside};
use sake_raster::geom::{Point, Size};
use sake_comctl32_core::pixels::{CLR_NONE, Cell, TOP, screen, speckled, under};
use super::making::{solid_width, tint, touch_corner};
use super::{Blend, List, list_of};

mod picture;
#[cfg(kani)]
pub(super) use picture::blend_kept;
mod presenting;
use presenting::{canvas_of, show, veiled};
use picture::{benched, blended, screened};

/// 画像を描く関数。
pub static APIS: [Api; 2] = [
    api!(Comctl32, "ImageList_Draw", portable image_list_draw),
    api!(Comctl32, "ImageList_DrawEx", image_list_draw_ex),
];

/// 並びの背景の色・選んだ項目の色を使う印。
const CLR_DEFAULT: u32 = 0xFF00_0000;
/// 選んだ項目の背景の色の番号 (COLOR_HIGHLIGHT)。
const HIGHLIGHT: u8 = 13;
/// 背景の色を使わない (ILD_TRANSPARENT)。
const TRANSPARENT: u32 = 1;
/// 前の色と混ぜる (ILD_BLEND25・ILD_BLEND50)。
const BLEND: u32 = 6;
/// 前の色と半分ずつ混ぜる (ILD_BLEND50。ILD_BLEND25 もあれば四分の一)。
const BLEND50: u32 = 4;
/// マスクを描く (ILD_MASK)。
const MASK: u32 = 0x10;
/// 帯の画素をそのまま写す (ILD_IMAGE)。
const IMAGE: u32 = 0x20;
/// 混ぜる色なしで色表を混ぜる色。
const WHITE: Rgb = Rgb { red: 0xFF, green: 0xFF, blue: 0xFF };

/// 描き方 (マスクを使うものは、そのビットマップ)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Way {
    /// 帯の画素をそのまま写す。
    Whole,
    /// マスクの白黒を写す。
    MaskCopy(Hgdi),
    /// マスクの黒い所を黒くする。
    MaskOnly(Hgdi),
    /// 透ける所を残して描く。
    Clear(Hgdi),
    /// 透ける所をこの色にして写す。
    Back(Hgdi, Rgb),
}

/// 印 `style` と背景の色 `back` (CLR_DEFAULT は解いた後) での、マスク `mask` の並びの描き方。
///
/// # 契約
/// - 後: マスクの無い並びと ILD_IMAGE は `Whole`、ILD_MASK は背景の色が無ければ `MaskOnly`、あれば `MaskCopy`、他は背景の色の有無で `Clear` か `Back`。ILD_TRANSPARENT は背景の色を無いものにする @kani(imagelist_ways) @test(sake::guests imageops::the_default_host_matches_windows)
pub(super) const fn way_of(style: u32, back: u32, mask: Option<Hgdi>) -> Way {
    let clear = back == CLR_NONE || style & TRANSPARENT != 0;
    let Some(mask) = mask else { return Way::Whole };
    if style & (MASK | IMAGE) == IMAGE {
        return Way::Whole;
    }
    match (style & MASK != 0, clear) {
        (true, true) => Way::MaskOnly(mask),
        (true, false) => Way::MaskCopy(mask),
        (false, true) => Way::Clear(mask),
        (false, false) => Way::Back(mask, under(back)),
    }
}

/// 画像を描く頼み。
#[derive(Clone, Copy, Debug)]
struct Job {
    /// 画像の番号。
    index: u32,
    /// 描く先の DC。
    dc: u32,
    /// 描く先の左上。
    at: (i32, i32),
    /// 描く大きさ (0 なら画像の大きさ)。
    size: (u32, u32),
    /// 背景の色。
    back: u32,
    /// 前の色。
    fore: u32,
    /// ILD_* の印。
    style: u32,
}

/// 描く画像のある所。
#[derive(Clone, Copy, Debug)]
struct Picture {
    /// ビットマップ。
    bitmap: Hgdi,
    /// 左上。
    at: (i32, i32),
    /// どう用意したか。
    made: Made,
}

/// 描く画像の用意の仕方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Made {
    /// 並びの帯の画像そのもの。
    Strip,
    /// 全ての画素を混ぜて、帯の空いた枠に置いた (透ける画素も黒でない。帯の外は黒)。
    Spare,
    /// 全ての画素を混ぜた、描いた後に消すビットマップ (透ける画素も黒でない)。
    Mixed,
    /// 一つおきの画素を前の色にした、描いた後に消すビットマップ。
    Speckled,
}

/// 印 `style` の混ぜる割合。
///
/// # 契約
/// - 後: ILD_BLEND50 があって ILD_BLEND25 が無ければ `Half`、他は `Quarter` @kani(imagelist_ways) @test(sake::guests imagemix::the_default_host_matches_windows)
pub(super) const fn share_of(style: u32) -> Share {
    if style & BLEND == BLEND50 { Share::Half } else { Share::Quarter }
}

/// 幅と高さの大きさ。
const fn sized((width, height): (i32, i32)) -> Size<i32> {
    Size { width, height }
}

/// 並び `list` の画像を `job` のとおりに描く。
///
/// # 契約
/// - 拒む: 描けない DC、大きさが 0 以下の並びは `Unsupported`、`blended` の拒むもの
/// - 後: [`way_of`] の描き方で描いた @test(sake::guests imageops::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Comctl32>, &str, u32, Job) -> Result<Reply, End>)]
fn draw(ctx: &mut Ctx<'_, '_, Comctl32>, api: &'static str, handle: u32, job: Job) -> Result<Reply, End> {
    let Some(list) = list_of(ctx, api, handle)? else { return Ok(Reply::Return(FALSE)) };
    if job.index >= list.count {
        return Ok(Reply::Return(FALSE));
    }
    if job.dc == 0 {
        ctx.set_last_error(WinError::INVALID_HANDLE)?;
        return Ok(Reply::Return(TRUE));
    }
    solid_width(api, &list)?;
    let (cell, whole) = frame(job.index, list.size);
    let side = |asked: u32, own: i32| if asked == 0 { own } else { asked.cast_signed() };
    let size = (side(job.size.0, whole.0), side(job.size.1, whole.1));
    let back = if job.back == CLR_DEFAULT { list.background } else { job.back };
    let fore = if job.fore == CLR_DEFAULT { needs::system_color(HIGHLIGHT) } else { job.fore };
    let masked = list.mask.is_some();
    let mixes = job.style & BLEND != 0;
    // マスクのある並びの前の色の無い混ぜ方は、背景の色を使わない。描く先と混ぜるのは 16 ビットの帯の画像だけで、他は一つおきに透けさせる。
    let through = masked && fore == CLR_NONE && mixes;
    let blends = mixes && (!through || (list.grain == Grain::Section(Depth::Rgb555) && job.style & MASK == 0));
    let back = if through { CLR_NONE } else { back };
    let way = way_of(job.style, back, list.mask);
    let fresh = mixes && benched(ctx, size);
    let onto = Side::Dc(job.dc);
    let picture = if blends { blended(ctx, api, (handle, &list, fresh), &job, size, fore)? } else { Picture { bitmap: list.image, at: cell, made: Made::Strip } };
    if masked && back != CLR_NONE && job.style & TRANSPARENT == 0 {
        touch_corner(ctx, api, &list)?;
    }
    let source = Side::Bitmap(picture.bitmap);
    let drawn = Place { to: job.at, size, from: picture.at };
    let sieved = through && !blends;
    let hole = match list.mask {
        Some(mask) if sieved => screened(ctx, api, &list, mask, job.index, size)?,
        Some(_) | None => cell,
    };
    let veil = Place { to: job.at, size, from: hole };
    match way {
        Way::Whole => {
            if picture.made == Made::Spare {
                let canvas = canvas_of(ctx, api, picture, None, size)?;
                show(ctx, api, onto, canvas, drawn, Stamp::Copy)?;
            } else {
                needs::stamp_strip(ctx, api, onto, source, drawn, Stamp::Copy)?;
            }
        }
        Way::MaskCopy(mask) => needs::stamp_strip(ctx, api, onto, Side::Bitmap(mask), veil, Stamp::Copy)?,
        Way::MaskOnly(mask) => needs::stamp_strip(ctx, api, onto, Side::Bitmap(mask), veil, Stamp::And)?,
        Way::Clear(mask) => match picture.made {
            Made::Strip | Made::Speckled => {
                let tinted = list.background != CLR_NONE && picture.made == Made::Strip;
                if tinted {
                    tint(ctx, api, &list, job.index, under(CLR_NONE))?;
                }
                needs::stamp_strip(ctx, api, onto, Side::Bitmap(mask), veil, Stamp::And)?;
                if sieved {
                    let canvas = canvas_of(ctx, api, picture, None, size)?;
                    needs::stamp_strip(ctx, api, Side::Bitmap(canvas), Side::Bitmap(mask), Place { to: (0, 0), ..veil }, Stamp::Without)?;
                    show(ctx, api, onto, canvas, drawn, Stamp::Or)?;
                } else {
                    needs::stamp_strip(ctx, api, onto, source, drawn, Stamp::Or)?;
                }
                if tinted {
                    tint(ctx, api, &list, job.index, under(list.background))?;
                }
            }
            Made::Spare | Made::Mixed => {
                let ground = if through { Some(&job) } else { None };
                let canvas = veiled(ctx, api, picture, (mask, ground), veil, under(CLR_NONE))?;
                needs::stamp_strip(ctx, api, onto, Side::Bitmap(mask), veil, Stamp::And)?;
                show(ctx, api, onto, canvas, drawn, Stamp::Or)?;
            }
        },
        Way::Back(mask, color) => {
            if picture.made != Made::Spare && needs::holds_color(ctx, api, list.image, color)? {
                needs::tint_strip(ctx, api, picture.bitmap, mask, Place { to: picture.at, size, from: cell }, color)?;
                needs::stamp_strip(ctx, api, onto, source, drawn, Stamp::Copy)?;
                if picture.made == Made::Strip {
                    tint(ctx, api, &list, job.index, under(list.background))?;
                }
            } else {
                benched(ctx, size);
                let canvas = veiled(ctx, api, picture, (mask, None), veil, color)?;
                show(ctx, api, onto, canvas, drawn, Stamp::Copy)?;
            }
        }
    }
    match picture.made {
        Made::Strip | Made::Spare => {}
        Made::Mixed | Made::Speckled => needs::delete_bitmap(ctx, picture.bitmap)?,
    }
    Ok(Reply::Return(TRUE))
}

/// 並び `handle` の `index` 番目の画像を、背景の色を使わずに DC の `at` に描く ([`draw`])。
///
/// # 契約
/// - 拒む: [`draw`] の拒むもの
/// - 後: [`draw`] と同じ @test(sake::guests toolbarpaint::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — [`draw`] に従う
pub(super) fn paint_clear(ctx: &mut Ctx<'_, '_, Comctl32>, api: &'static str, (handle, index): (u32, u32), (dc, at): (u32, (i32, i32))) -> Result<(), End> {
    draw(ctx, api, handle, Job { index, dc, at, size: (0, 0), back: CLR_NONE, fore: CLR_DEFAULT, style: TRANSPARENT })?;
    Ok(())
}

/// `ImageList_Draw(並び, 番号, DC, x, y, 印)`。
///
/// # 契約
/// - 拒む: [`draw`] の拒むもの
/// - 後: 画像の大きさ、並びの背景の色、選んだ項目の色の ImageList_DrawEx と同じ @test(sake::guests imageops::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Comctl32>, (ImageList, Index, Hdc, Coord, Coord, Flags)) -> Result<Reply, End>)]
fn image_list_draw(ctx: &mut Ctx<'_, '_, Comctl32>, (list, index, dc, x, y, style): (ImageList, Index, Hdc, Coord, Coord, Flags)) -> Result<Reply, End> {
    draw(ctx, "ImageList_Draw", list.0, Job { index: index.0, dc: dc.0, at: (x.0, y.0), size: (0, 0), back: CLR_DEFAULT, fore: CLR_DEFAULT, style: style.0 })
}

/// `ImageList_DrawEx(並び, 番号, DC, x, y, 幅, 高さ, 背景の色, 前の色, 印)`。
///
/// # 契約
/// - 拒む: [`draw`] の拒むもの
/// - 後: 並びが NULL か番号が数の外なら FALSE。DC が NULL なら TRUE で最後のエラーが ERROR_INVALID_HANDLE。他は描いて TRUE @test(sake::guests imageops::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Comctl32>, (ImageList, Index, Hdc, Coord, Coord, Extent, Extent, Color, Color, Flags)) -> Result<Reply, End>)]
fn image_list_draw_ex(ctx: &mut Ctx<'_, '_, Comctl32>, (list, index, dc, x, y, width, height, back, fore, style): (ImageList, Index, Hdc, Coord, Coord, Extent, Extent, Color, Color, Flags)) -> Result<Reply, End> {
    draw(ctx, "ImageList_DrawEx", list.0, Job { index: index.0, dc: dc.0, at: (x.0, y.0), size: (width.0.cast_unsigned(), height.0.cast_unsigned()), back: back.0, fore: fore.0, style: style.0 })
}
