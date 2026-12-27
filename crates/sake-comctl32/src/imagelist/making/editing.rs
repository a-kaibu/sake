//! 作った一覧を変える: 像を外す、背景の色と像の大きさを置く。

use super::*;

/// `ImageList_Remove(並び, 番号)`。
///
/// # 契約
/// - 拒む: [`list_of`] の拒むもの、写せない帯は `End`
/// - 後: 並びが NULL か、番号が -1 でなく数の外なら FALSE。-1 なら画像の数を 0 にし、他は後ろの画像を前へ詰めて空いた枠を 0 にして TRUE。最後のエラーは変えない @test(sake::guests imageops::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Comctl32>, (ImageList, Index)) -> Result<Reply, End>)]
pub(super) fn image_list_remove(ctx: &mut Ctx<'_, '_, Comctl32>, (handle, index): (ImageList, Index)) -> Result<Reply, End> {
    const API: &str = "ImageList_Remove";
    let Some(mut list) = list_of(ctx, API, handle.0)? else { return Ok(Reply::Return(FALSE)) };
    if index.0 == u32::MAX {
        for bitmap in [Some(list.image), list.mask].into_iter().flatten() {
            needs::edit_strip(ctx, API, bitmap, [0, 0, i32::MAX, i32::MAX], |_, _, _| 0)?;
        }
        list.count = 0;
        list.untouched = list.grain != Grain::Screen;
    } else if index.0 < list.count {
        list.count = list.count.saturating_sub(1);
        for bitmap in [Some(list.image), list.mask].into_iter().flatten() {
            for at in index.0..list.count {
                let (to, size) = frame(at, list.size);
                let (from, _) = frame(at.saturating_add(1), list.size);
                needs::stamp_strip(ctx, API, Side::Bitmap(bitmap), Side::Bitmap(bitmap), Place { to, size, from }, Stamp::Copy)?;
            }
            let ((x, y), (width, height)) = frame(list.count, list.size);
            needs::edit_strip(ctx, API, bitmap, [x, y, width, height], |_, _, _| 0)?;
        }
    } else {
        return Ok(Reply::Return(FALSE));
    }
    ctx.dll_mut().lists.insert(handle.0, list);
    Ok(Reply::Return(TRUE))
}

/// `ImageList_SetBkColor(並び, 色)`。
///
/// # 契約
/// - 拒む: [`list_of`] の拒むもの、読み書きできない帯は `End`
/// - 後: 前の背景の色 (並びが NULL なら 0)。透ける画素は新しい色になり、CLR_NONE なら色だけが 0 で上の 8 ビットは残る。最後のエラーは変えない @test(sake::guests imageops::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Comctl32>, (ImageList, Color)) -> Result<Reply, End>)]
pub(super) fn image_list_set_bk_color(ctx: &mut Ctx<'_, '_, Comctl32>, (handle, color): (ImageList, Color)) -> Result<Reply, End> {
    const API: &str = "ImageList_SetBkColor";
    let Some(mut list) = list_of(ctx, API, handle.0)? else { return Ok(Reply::Return(0)) };
    let previous = list.background;
    list.background = color.0;
    if previous != color.0 {
        if color.0 != CLR_NONE {
            touch_corner(ctx, API, &list)?;
        }
        for index in 0..list.count {
            match list.mask {
                Some(mask) if color.0 == CLR_NONE => {
                    let (at, size) = frame(index, list.size);
                    needs::stamp_strip(ctx, API, Side::Bitmap(list.image), Side::Bitmap(mask), Place { to: at, size, from: at }, Stamp::Without)?;
                }
                Some(_) | None => tint(ctx, API, &list, index, under(color.0))?,
            }
        }
    }
    ctx.dll_mut().lists.insert(handle.0, list);
    Ok(Reply::Return(previous))
}

/// `ImageList_SetIconSize(並び, 幅, 高さ)`。
///
/// # 契約
/// - 拒む: [`list_of`] の拒むもの、帯を作れなければ `End`
/// - 後: 並びが NULL か、大きさが今と同じなら FALSE。他は画像の数を 0 にし、新しい大きさの帯に替えて TRUE。幅か高さが負なら最後のエラーを ERROR_INVALID_PARAMETER にする @test(sake::guests imageops::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 帯を替えた後で止まる
#[flux_rs::spec(fn(&mut Ctx<Comctl32>, (ImageList, Extent, Extent)) -> Result<Reply, End>)]
pub(super) fn image_list_set_icon_size(ctx: &mut Ctx<'_, '_, Comctl32>, (handle, width, height): (ImageList, Extent, Extent)) -> Result<Reply, End> {
    const API: &str = "ImageList_SetIconSize";
    let Some(mut list) = list_of(ctx, API, handle.0)? else { return Ok(Reply::Return(FALSE)) };
    let size = [width.0, height.0].map(i32::cast_unsigned);
    if list.size == size {
        return Ok(Reply::Return(FALSE));
    }
    (list.size, list.count) = (size, 0);
    list.untouched = list.grain != Grain::Screen;
    if solid_width(API, &list).is_ok() {
        for bitmap in [Some(list.image), list.mask].into_iter().flatten() {
            needs::delete_bitmap(ctx, bitmap)?;
        }
        (list.image, list.mask) = strips(ctx, API, list.grain, list.mask.is_some(), size, list.capacity.saturating_add(SPARE))?;
    }
    ctx.dll_mut().lists.insert(handle.0, list);
    if width.0 < 0 || height.0 < 0 {
        ctx.set_last_error(WinError::INVALID_PARAMETER)?;
    }
    Ok(Reply::Return(TRUE))
}
