//! 画像の並びを作り、画像を足し、消し、背景の色と大きさを替える関数。
//!
//! 日本語版の Windows 実機 (comctl32 5.82、guest/imageops.golden・guest/imageextra.golden) で測った決まり:
//! - 帯の画素の形は ILC_* の色の印で決まる: 印なしと 4 は VGA の 16 色、8 は中間調のパレットの 256 色、0x10 は 5・5・5、
//!   0x18 は 24 ビット、0x20 は 32 ビットの DIB セクション、0xFE は画面と同じ装置のビットマップ。
//! - 足した画像の、マスクが白い画素は 0 (背景の色があればその色) になる。マスクの NULL は全て黒と同じ。
//! - 背景の実の色を決めると、帯の左上の画素に色を置いて戻すので、その画素の上の 8 ビットが 0 になる。

use sake_num::{Absent, OrAbsent};
use sake::end::End;
use sake::win::{Reply, state};
use sake::win::api::{Api, FALSE, TRUE, api, unsupported};
use sake::win::args::{Color, DataLength, Extent, Flags, Hbitmap, ImageList, Index};
use crate::cases::Comctl32Case;
use crate::{Comctl32, needs};
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake_gdi32::Hgdi;
use sake_gdi32::draw::{Grain, Place, Side, Stamp};
use sake_gdi32::surface::{Depth, Rgb};

use sake_comctl32_core::layout::{Adding, Capacity, capacities, expanse, frame, room};
use sake_comctl32_core::pixels::{CLR_NONE, Cell, Hidden, Key, under};
use super::{List, list_of};

/// 画像の並びを作って変える関数。
pub static APIS: [Api; 6] = [
    api!(Comctl32, "ImageList_Add", image_list_add),
    api!(Comctl32, "ImageList_AddMasked", image_list_add_masked),
    api!(Comctl32, "ImageList_Create", portable image_list_create),
    api!(Comctl32, "ImageList_Remove", portable image_list_remove),
    api!(Comctl32, "ImageList_SetBkColor", image_list_set_bk_color),
    api!(Comctl32, "ImageList_SetIconSize", portable image_list_set_icon_size),
];

/// 白黒のマスクの白い画素の値。
const WHITE: u32 = 0x00FF_FFFF;
/// 画像を足せなかった答え。
pub(super) const NOT_ADDED: u32 = u32::MAX;
/// 作った帯の、持てる数の他の枠の数 (混ぜた画像を作る所)。
const SPARE: u32 = 1;
/// マスクのある並びの印。
const ILC_MASK: u32 = 1;

/// 印 `flags` の並びの、帯の画素の形とマスクの有無。
///
/// # 契約
/// - 拒む: 色の形でない印は `Ok(None)` (ImageList_Create は NULL)。下の 8 ビットの他の印は、測っていないので `ListFlags`
/// - 後: 色の印の表の形と、ILC_MASK があれば真 @kani(imagelist_flags) @test(sake::guests imageops::the_default_host_matches_windows)
pub(super) const fn shape_of(flags: u32) -> Result<Option<(Grain, bool)>, Comctl32Case> {
    if flags > 0xFF {
        return Err(Comctl32Case::ListFlags);
    }
    let grain = match flags & 0xFE {
        0 | 4 => Grain::Section(Depth::Indexed4),
        8 => Grain::Section(Depth::Indexed8),
        0x10 => Grain::Section(Depth::Rgb555),
        0x18 => Grain::Section(Depth::Rgb24),
        0x20 => Grain::Section(Depth::Rgb32),
        0xFE => Grain::Screen,
        _ => return Ok(None),
    };
    Ok(Some((grain, flags & ILC_MASK != 0)))
}

/// 形 `grain` で画像 `cells` 枚の枠のある色の帯と、`masked` ならマスクの帯を作る。
///
/// # 契約
/// - 拒む: 帯を作れない大きさなら `api` の `Unsupported`、場所やオブジェクトが尽きれば `Limit`
/// - 後: 画素が全て 0 の、横に 4 枚ずつ並ぶ帯 @test(sake::guests imageops::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 色の帯を作った後で止まる
#[flux_rs::spec(fn(&mut Ctx<Comctl32>, &str, Grain, bool, [u32; 2], u32) -> Result<(Hgdi, Option<Hgdi>), End>)]
fn strips(ctx: &mut Ctx<'_, '_, Comctl32>, api: &'static str, grain: Grain, masked: bool, size: [u32; 2], cells: u32) -> Result<(Hgdi, Option<Hgdi>), End> {
    let size = expanse(size.into(), cells);
    let image = needs::make_strip(ctx, api, grain, size)?;
    let mask = if masked { Some(needs::make_strip(ctx, api, Grain::Mono, size)?) } else { None };
    Ok((image, mask))
}

/// 並び `list` の帯を、画像 `capacity` 枚を持てるものに替える。
///
/// # 契約
/// - 拒む: [`strips`] の拒むもの、写せない帯は `End`
/// - 後: 前の帯の画素を左上に写した新しい帯で、前の帯のビットマップは無い @test(sake::guests imageops::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx, list — 新しい帯を作った後で止まる
#[flux_rs::spec(fn(&mut Ctx<Comctl32>, &str, &mut List, u32) -> Result<(), End>)]
fn stretch(ctx: &mut Ctx<'_, '_, Comctl32>, api: &'static str, list: &mut List, capacity: u32) -> Result<(), End> {
    let (image, mask) = strips(ctx, api, list.grain, list.mask.is_some(), list.size, capacity.saturating_add(SPARE))?;
    for (new, old) in [(Some(image), Some(list.image)), (mask, list.mask)] {
        let (Some(new), Some(old)) = (new, old) else { continue };
        copy_all(ctx, api, new, old)?;
        needs::delete_bitmap(ctx, old)?;
    }
    (list.image, list.mask, list.capacity) = (image, mask, capacity);
    Ok(())
}

/// ビットマップ `from` の全体を `to` の左上へ写す。
///
/// # 契約
/// - 拒む: 写せないビットマップは `End`
/// - 後: 重なる画素が `from` の画素 @test(sake::guests imageops::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Comctl32>, &str, Hgdi, Hgdi) -> Result<(), End>)]
fn copy_all(ctx: &mut Ctx<'_, '_, Comctl32>, api: &'static str, to: Hgdi, from: Hgdi) -> Result<(), End> {
    let (width, height) = needs::strip_size(ctx, api, from)?;
    let ((..), size) = frame(0, [width, height]);
    needs::stamp_strip(ctx, api, Side::Bitmap(to), Side::Bitmap(from), Place { to: (0, 0), size, from: (0, 0) }, Stamp::Copy)
}

/// 並び `list` の画像 `index` の、マスクの白い画素を `color` にする。
///
/// # 契約
/// - 拒む: 読み書きできない帯は `End`
/// - 後: マスクが無ければ何もしない。他は枠の中のマスクの白い画素だけが `color` (上の 8 ビットは 0) @test(sake::guests imageops::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Comctl32>, &str, &List, u32, Rgb) -> Result<(), End>)]
pub(super) fn tint(ctx: &mut Ctx<'_, '_, Comctl32>, api: &'static str, list: &List, index: u32, color: Rgb) -> Result<(), End> {
    let Some(mask) = list.mask else { return Ok(()) };
    let (at, size) = frame(index, list.size);
    needs::tint_strip(ctx, api, list.image, mask, Place { to: at, size, from: at }, color)
}

/// 帯の左上の画素に色を置いて戻す (上の 8 ビットが 0 になる)。
///
/// # 契約
/// - 拒む: 読み書きできない帯は `End`
/// - 後: 左上の画素の上の 8 ビットだけが 0 @test(sake::guests imageextra::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Comctl32>, &str, &List) -> Result<(), End>)]
pub(super) fn touch_corner(ctx: &mut Ctx<'_, '_, Comctl32>, api: &'static str, list: &List) -> Result<(), End> {
    needs::edit_strip(ctx, api, list.image, [0, 0, 1, 1], |_, _, old| old & 0x00FF_FFFF)
}

/// `ImageList_Create(幅, 高さ, 印, 始めの数, 増やす数)`。
///
/// # 契約
/// - 拒む: 下の 8 ビットの他の印は `Unsupported`、帯を作れなければ `End`
/// - 後: 幅か高さが 0 以下か、色の形でない印なら NULL。他は画像の無い、背景の色の無い並びのハンドル。最後のエラーは変えない @test(sake::guests imageops::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 帯を作った後で止まる
#[flux_rs::spec(fn(&mut Ctx<Comctl32>, (Extent, Extent, Flags, DataLength, DataLength)) -> Result<Reply, End>)]
fn image_list_create(ctx: &mut Ctx<'_, '_, Comctl32>, (width, height, flags, initial, grow): (Extent, Extent, Flags, DataLength, DataLength)) -> Result<Reply, End> {
    const API: &str = "ImageList_Create";
    if width.0 <= 0 || height.0 <= 0 {
        return Ok(Reply::Return(0));
    }
    let Some((grain, masked)) = shape_of(flags.0).map_err(|case| unsupported(API, case))? else { return Ok(Reply::Return(0)) };
    let size = [width.0, height.0].map(i32::cast_unsigned);
    let Capacity { initial: capacity, grow } = capacities(Capacity { initial: initial.0, grow: grow.0 });
    let (image, mask) = strips(ctx, API, grain, masked, size, capacity.saturating_add(SPARE))?;
    let list = List { size, count: 0, capacity, grow: Some(grow), grain, background: CLR_NONE, image, mask, untouched: grain != Grain::Screen, blend: None };
    Ok(Reply::Return(ctx.dll_mut().insert_list(list).ok_or(End::Limit(kome::Resource::Objects))?))
}

/// `ImageList_Add(並び, 色, マスク)`: ビットマップを横に切って画像を足す。
///
/// # 契約
/// - 拒む: [`list_of`] の拒むもの、大きさが 0 以下の並び、読めないビットマップ、流れから読んだ並びの帯を伸ばすとき (Windows で測っていない) は `Unsupported`、帯を作れなければ `End`
/// - 後: 並びか色が NULL か、色の幅が画像より狭ければ -1。他は幅に入る数の画像を足して始めの番号を返す。マスクが NULL なら全てが透けない。DIB セクションの並びに初めて足すと最後のエラーを ERROR_INVALID_HANDLE にする @test(sake::guests imageops::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 帯を替えた後で止まる
#[flux_rs::spec(fn(&mut Ctx<Comctl32>, (ImageList, Hbitmap, Hbitmap)) -> Result<Reply, End>)]
fn image_list_add(ctx: &mut Ctx<'_, '_, Comctl32>, (handle, image, mask): (ImageList, Hbitmap, Hbitmap)) -> Result<Reply, End> {
    const API: &str = "ImageList_Add";
    let Some(Target { handle, list, image }) = target(ctx, API, handle, image)? else { return Ok(Reply::Return(NOT_ADDED)) };
    let mask = (mask.0 != 0).then_some(Hgdi(mask.0));
    append(ctx, API, Target { handle, list, image }, mask)
}

/// `ImageList_AddMasked(並び, 色, 透かす色)`: 透かす色の画素からマスクを作り、元のビットマップのその画素を黒にしてから足す。
///
/// # 契約
/// - 拒む: [`image_list_add`] の拒むもの、24 と 32 ビットの他の元のビットマップと、上の 8 ビットのある測っていない色は `Unsupported`
/// - 後: 並びか色が NULL なら -1 で何も変えない。他は元のビットマップを書き換えて足し、始めの番号を返す (guest/imagemasked.golden) @test(sake::guests imagemasked::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 元のビットマップを書き換えた後で止まる
#[flux_rs::spec(fn(&mut Ctx<Comctl32>, (ImageList, Hbitmap, Color)) -> Result<Reply, End>)]
fn image_list_add_masked(ctx: &mut Ctx<'_, '_, Comctl32>, (handle, image, color): (ImageList, Hbitmap, Color)) -> Result<Reply, End> {
    const API: &str = "ImageList_AddMasked";
    let Some(Target { handle, list, image }) = target(ctx, API, handle, image)? else { return Ok(Reply::Return(NOT_ADDED)) };
    let key = Key::of(color.0).ok_or(unsupported(API, Comctl32Case::MaskColor))?;
    if !matches!(needs::strip_depth(ctx, API, image)?, Depth::Rgb24 | Depth::Rgb32) {
        return Err(unsupported(API, Comctl32Case::MaskSourceDepth));
    }
    let size = needs::strip_size(ctx, API, image)?;
    let area = [0, 0, size.0.cast_signed(), size.1.cast_signed()];
    let pixels = needs::strip_pixels(ctx, API, image, area)?;
    let hidden = Hidden::new(size.0, &pixels, key).ok_or(state("左上の画素"))?;
    let mask = needs::make_strip(ctx, API, Grain::Mono, size)?;
    needs::edit_strip(ctx, API, mask, area, |x, y, old| if hidden.at(Cell { x, y }) { WHITE } else { old })?;
    needs::edit_strip(ctx, API, image, area, |x, y, old| if hidden.at(Cell { x, y }) { 0 } else { old })?;
    let added = append(ctx, API, Target { handle, list, image }, Some(mask));
    needs::delete_bitmap(ctx, mask)?;
    added
}

/// 画像を足す先の並びと、足す画像のビットマップ。
struct Target {
    handle: ImageList,
    list: List,
    image: Hgdi,
}

/// 足す関数の始め: 並びを借り、画像のビットマップがあるか確かめる。
///
/// # 契約
/// - 拒む: [`list_of`] の拒むもの
/// - 後: 並びか画像が NULL なら `None` @test(sake::guests imageops::the_default_host_matches_windows) @test(sake::guests imagemasked::the_default_host_matches_windows)
fn target(ctx: &Ctx<'_, '_, Comctl32>, api: &'static str, handle: ImageList, image: Hbitmap) -> Result<Option<Target>, End> {
    let Some(list) = list_of(ctx, api, handle.0)? else { return Ok(None) };
    Ok((image.0 != 0).then_some(Target { handle, list, image: Hgdi(image.0) }))
}

/// 並びへ、ビットマップを横に切った画像を足す。
///
/// # 契約
/// - 拒む: [`image_list_add`] の拒むもの
/// - 後: 色の幅が画像より狭ければ -1。他は足した始めの番号 @test(sake::guests imageops::the_default_host_matches_windows) @test(sake::guests imagemasked::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 帯を替えた後で止まる
fn append(ctx: &mut Ctx<'_, '_, Comctl32>, api: &'static str, Target { handle, mut list, image }: Target, mask: Option<Hgdi>) -> Result<Reply, End> {
    let (width, _) = needs::strip_size(ctx, api, image)?;
    let more = solid_width(api, &list).map(|each| width.checked_div(each).absent(Absent::DividedByZero, 0))?;
    if more == 0 {
        return Ok(Reply::Return(NOT_ADDED));
    }
    let first = list.count;
    make_room(ctx, api, &mut list, more)?;
    for step in 0..more {
        let (to, size) = frame(first.saturating_add(step), list.size);
        let (from, _) = frame(0, list.size);
        let from = (size.0.saturating_mul(step.min(i32::MAX.cast_unsigned()).cast_signed()), from.1);
        let place = Place { to, size, from };
        needs::stamp_strip(ctx, api, Side::Bitmap(list.image), Side::Bitmap(image), place, Stamp::Copy)?;
        if let (Some(strip), Some(mask)) = (list.mask, mask) {
            needs::stamp_strip(ctx, api, Side::Bitmap(strip), Side::Bitmap(mask), place, Stamp::Copy)?;
            needs::stamp_strip(ctx, api, Side::Bitmap(list.image), Side::Bitmap(strip), Place { to, size, from: to }, Stamp::Without)?;
            if list.background != CLR_NONE {
                tint(ctx, api, &list, first.saturating_add(step), under(list.background))?;
            }
        }
    }
    list.count = first.saturating_add(more);
    let first_touch = std::mem::replace(&mut list.untouched, false);
    ctx.dll_mut().lists.insert(handle.0, list);
    if first_touch {
        ctx.set_last_error(WinError::INVALID_HANDLE)?;
    }
    Ok(Reply::Return(first))
}

/// 並び `list` の画像の幅。
///
/// # 契約
/// - 拒む: 幅か高さが 0 以下の並び (ImageList_SetIconSize で作れる。足すと Windows で測っていない) は `api` の `Unsupported`
/// - 後: 1 以上の幅 @test(sake::guests imageops::the_default_host_matches_windows)
pub(super) fn solid_width(api: &'static str, list: &List) -> Result<u32, End> {
    if list.size.iter().any(|side| side.cast_signed() <= 0) { Err(unsupported(api, Comctl32Case::FlatList)) } else { Ok(list.size[0]) }
}

/// 並び `list` の帯に `more` 枚を足す場所を作る。
///
/// # 契約
/// - 拒む: 流れから読んだ並びの帯を伸ばすとき (Windows で測っていない) は `api` の `Unsupported`、帯を作れなければ `End`
/// - 後: 足りなければ [`room`] の数の帯に替え、足りれば何もしない @test(sake::guests imageops::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx, list — 帯を作った後で止まる
#[flux_rs::spec(fn(&mut Ctx<Comctl32>, &str, &mut List, u32) -> Result<(), End>)]
pub(super) fn make_room(ctx: &mut Ctx<'_, '_, Comctl32>, api: &'static str, list: &mut List, more: u32) -> Result<(), End> {
    let grow = list.grow.ok_or(unsupported(api, Comctl32Case::ReadListGrowth))?;
    let capacity = room(Adding { capacity: list.capacity, count: list.count, more, grow });
    if capacity == list.capacity { Ok(()) } else { stretch(ctx, api, list, capacity) }
}

/// `ImageList_Remove(並び, 番号)`。
///
/// # 契約
/// - 拒む: [`list_of`] の拒むもの、写せない帯は `End`
/// - 後: 並びが NULL か、番号が -1 でなく数の外なら FALSE。-1 なら画像の数を 0 にし、他は後ろの画像を前へ詰めて空いた枠を 0 にして TRUE。最後のエラーは変えない @test(sake::guests imageops::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Comctl32>, (ImageList, Index)) -> Result<Reply, End>)]
fn image_list_remove(ctx: &mut Ctx<'_, '_, Comctl32>, (handle, index): (ImageList, Index)) -> Result<Reply, End> {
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
fn image_list_set_bk_color(ctx: &mut Ctx<'_, '_, Comctl32>, (handle, color): (ImageList, Color)) -> Result<Reply, End> {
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
fn image_list_set_icon_size(ctx: &mut Ctx<'_, '_, Comctl32>, (handle, width, height): (ImageList, Extent, Extent)) -> Result<Reply, End> {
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
