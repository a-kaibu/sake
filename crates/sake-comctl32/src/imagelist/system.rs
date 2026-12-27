//! システムのイメージ一覧。shell32 の SHGetFileInfoW が、comctl32 の一覧として作らせる。絵は sake の自前のもの
//! ([`sake_comctl32_core::sysart`])。

use sake::end::End;
use sake_num::{Absent, OrAbsent as _};
use sake_raster::geom::{Point, Size};
use sake::win::Reply;
use sake::win::api::{Api, api};
use sake::win::args::DataLength;
use sake::win::ctx::Ctx;
use sake_comctl32_core::layout::frame;
use sake_comctl32_core::pixels::CLR_NONE;
use sake_comctl32_core::sysart::{ALL, Art};
use sake_gdi32::draw::Grain;
use sake_gdi32::surface::Depth;

use super::List;
use super::making::strips;
use crate::{Comctl32, needs};

/// 作る帯の失敗に付ける名前。
const API: &str = "SystemImageList";

/// shell32 が呼ぶ、export しない入口。引数は一覧の絵の一辺の画素の数。
pub(crate) const ENTRY: Api = api!(Comctl32, "SystemImageList", system_image_list);

/// 白黒のマスクの白い画素の値。
const WHITE: u32 = 0x00FF_FFFF;

/// 一辺 `side` のシステムの一覧のハンドル。同じ大きさには同じハンドルを返す。
///
/// # 契約
/// - 拒む: 帯を作れなければ `End`
/// - 後: 全ての絵を入れた一覧のハンドル @test(sake::guests sysicons::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 帯を作った後で止まる
#[flux_rs::spec(fn(&mut Ctx<Comctl32>, (DataLength,)) -> Result<Reply, End>)]
fn system_image_list(ctx: &mut Ctx<'_, '_, Comctl32>, (side,): (DataLength,)) -> Result<Reply, End> {
    let side = side.0;
    if let Some(&handle) = ctx.dll().system.get(&side) {
        return Ok(Reply::Return(handle));
    }
    let count = u32::try_from(ALL.len()).map_err(|_| End::Limit(kome::Resource::Objects))?;
    let size = [side, side];
    let (image, mask) = strips(ctx, API, Grain::Section(Depth::Rgb32), true, size, count)?;
    for (index, art) in (0..count).zip(ALL) {
        paint(ctx, art, (image, mask), frame(index, size))?;
    }
    let list = List { size, count, capacity: count, grow: Some(1), grain: Grain::Section(Depth::Rgb32), background: CLR_NONE, image, mask, untouched: false, blend: None };
    let handle = ctx.dll_mut().insert_list(list).ok_or(End::Limit(kome::Resource::Objects))?;
    ctx.dll_mut().system.insert(side, handle);
    Ok(Reply::Return(handle))
}

/// 帯の枠 `at` に絵 `art` を描く。透ける画素は色を 0、マスクを白にする。
///
/// # 契約
/// - 拒む: 書けない帯は `End`
/// - 後: 枠の画素が絵の画素 @test(sake::guests sysicons::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Comctl32>, Art, (sake_gdi32::Hgdi, Option<sake_gdi32::Hgdi>), ((i32, i32), (i32, i32))) -> Result<(), End>)]
fn paint(ctx: &mut Ctx<'_, '_, Comctl32>, art: Art, (image, mask): (sake_gdi32::Hgdi, Option<sake_gdi32::Hgdi>), (origin, size): ((i32, i32), (i32, i32))) -> Result<(), End> {
    let side = Size { width: size.0.unsigned_abs(), height: size.1.unsigned_abs() };
    let corner = Point { x: origin.0, y: origin.1 };
    let area = [origin.0, origin.1, size.0, size.1];
    needs::edit_strip(ctx, API, image, area, |x, y, _| art.pixel_in(side, corner, Point { x, y }).absent(Absent::Empty, 0))?;
    let Some(mask) = mask else { return Ok(()) };
    needs::edit_strip(ctx, API, mask, area, |x, y, _| if art.pixel_in(side, corner, Point { x, y }).is_some() { 0 } else { WHITE })
}
