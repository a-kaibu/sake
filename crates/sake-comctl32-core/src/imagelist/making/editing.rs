//! 作った並びを変える: 画像を外す、背景の色と画像の大きさを置く。

use sake_gdi32_core::strip::{Grain, Place, Stamp};
use sake_winapi::args::{Color, Extent, Hbitmap, ImageList, Index};
use sake_winapi::step::{Answer, Halt, Step};

use super::next::{Next, Noted, Stored};
use super::{Begin, SPARE, solid_width, stamp, strips, tint};
use crate::imagelist::ink::{Bitmap, Cmd, Edit, Request, Script, Strips};
use sake_gdi32_core::dc::Hgdi;
use crate::imagelist::{List, Lists};
use crate::layout::frame;
use crate::pixels::{CLR_NONE, under};

/// Win32 の TRUE。
const TRUE: u32 = 1;
/// Win32 の FALSE。
const FALSE: u32 = 0;

/// 手順を頼み、済んだら並びを覚えて答える。
fn keep(script: Script, api: &'static str, handle: ImageList, stored: Stored) -> Step<Request, Next> {
    Step::Ask(script.run(api), Next::Store(handle.0, stored))
}

/// `ImageList_Remove(並び, 番号)`。
///
/// 並びが NULL か、番号が -1 でなく数の外なら FALSE。-1 なら画像の数を 0 にし、他は後ろの画像を前へ詰めて空いた枠を 0 にして TRUE。
/// 最後のエラーは変えない。
pub struct Remove;

impl Begin for Remove {
    type Args = (ImageList, Index);

    fn begin(state: Lists<'_>, (handle, index): Self::Args) -> Result<Step<Request, Next>, Halt> {
        let Some(mut list) = state.list(handle)?.cloned() else { return Ok(Step::Done(Answer::new(FALSE))) };
        let mut script = Script::default();
        if index.0 == u32::MAX {
            for bitmap in Strips::of(&list).bitmaps() {
                script.push(Cmd::Edit { bitmap, area: [0, 0, i32::MAX, i32::MAX], edit: Edit::Zero });
            }
            list.count = 0;
            list.untouched = list.grain != Grain::Screen;
        } else if index.0 < list.count {
            list.count = list.count.saturating_sub(1);
            for bitmap in Strips::of(&list).bitmaps() {
                for at in index.0..list.count {
                    let (to, size) = frame(at, list.size);
                    let (from, _) = frame(at.saturating_add(1), list.size);
                    stamp(&mut script, bitmap, bitmap, Place { to, size, from }, Stamp::Copy);
                }
                let (sake_geom::Point { x, y }, sake_geom::Size { width, height }) = frame(list.count, list.size);
                script.push(Cmd::Edit { bitmap, area: [x, y, width, height], edit: Edit::Zero });
            }
        } else {
            return Ok(Step::Done(Answer::new(FALSE)));
        }
        Ok(keep(script, "ImageList_Remove", handle, Stored { list: Box::new(list), slot: None, value: TRUE, noted: None }))
    }
}

/// `ImageList_Replace(並び, 番号, 色, マスク)`: 画像を一枚、ビットマップの左上で置き換える。
///
/// 日本語版の Windows 実機 (guest/imagereplace.golden) で測った決まり: 番号が数の外 (-1 を含む) なら FALSE。色のビットマップが画像より
/// 狭ければ、はみ出す列は前の画素のまま。色が NULL なら色の帯は前のまま、マスクが NULL ならマスクの帯は前のままで、どちらでも色の帯の
/// 透ける画素は 0 (背景の色があればその色) にして TRUE。マスクの無い並びはマスクの引数を使わない。最後のエラーは変えない。
pub struct Replace;

impl Begin for Replace {
    type Args = (ImageList, Index, Hbitmap, Hbitmap);

    fn begin(state: Lists<'_>, (handle, index, image, mask): Self::Args) -> Result<Step<Request, Next>, Halt> {
        let Some(list) = state.list(handle)?.cloned() else { return Ok(Step::Done(Answer::new(FALSE))) };
        if index.0 >= list.count {
            return Ok(Step::Done(Answer::new(FALSE)));
        }
        let mut script = Script::default();
        let held = Strips::of(&list);
        let (to, size) = frame(index.0, list.size);
        let (from, _) = frame(0, list.size);
        let cell = Place { to, size, from };
        if image.0 != 0 {
            stamp(&mut script, held.image, Bitmap::Held(Hgdi(image.0)), cell, Stamp::Copy);
        }
        if let Some(strip) = held.mask {
            if mask.0 != 0 {
                stamp(&mut script, strip, Bitmap::Held(Hgdi(mask.0)), cell, Stamp::Copy);
            }
            stamp(&mut script, held.image, strip, Place { to, size, from: to }, Stamp::Without);
            if list.background != CLR_NONE {
                tint(&mut script, &list, held, index.0, under(list.background));
            }
        }
        Ok(keep(script, "ImageList_Replace", handle, Stored { list: Box::new(list), slot: None, value: TRUE, noted: None }))
    }
}

/// 背景の色を `color` にする手順。
fn recolor(script: &mut Script, list: &List, color: u32) {
    let strips = Strips::of(list);
    if color != CLR_NONE {
        script.push(Cmd::Edit { bitmap: strips.image, area: [0, 0, 1, 1], edit: Edit::Cleared });
    }
    for index in 0..list.count {
        match strips.mask {
            Some(mask) if color == CLR_NONE => {
                let (at, size) = frame(index, list.size);
                stamp(script, strips.image, mask, Place { to: at, size, from: at }, Stamp::Without);
            }
            Some(_) | None => tint(script, list, strips, index, under(color)),
        }
    }
}

/// `ImageList_SetBkColor(並び, 色)`。
///
/// 前の背景の色 (並びが NULL なら 0)。透ける画素は新しい色になり、CLR_NONE なら色だけが 0 で上の 8 ビットは残る。最後のエラーは
/// 変えない。
pub struct SetBkColor;

impl Begin for SetBkColor {
    type Args = (ImageList, Color);

    fn begin(state: Lists<'_>, (handle, color): Self::Args) -> Result<Step<Request, Next>, Halt> {
        let Some(mut list) = state.list(handle)?.cloned() else { return Ok(Step::Done(Answer::new(0))) };
        let previous = list.background;
        list.background = color.0;
        let mut script = Script::default();
        if previous != color.0 {
            recolor(&mut script, &list, color.0);
        }
        Ok(keep(script, "ImageList_SetBkColor", handle, Stored { list: Box::new(list), slot: None, value: previous, noted: None }))
    }
}

/// `ImageList_SetIconSize(並び, 幅, 高さ)`。
///
/// 並びが NULL か、大きさが今と同じなら FALSE。他は画像の数を 0 にし、新しい大きさの帯に替えて TRUE。幅か高さが負なら最後のエラーを
/// ERROR_INVALID_PARAMETER にする。
pub struct SetIconSize;

impl Begin for SetIconSize {
    type Args = (ImageList, Extent, Extent);

    fn begin(state: Lists<'_>, (handle, width, height): Self::Args) -> Result<Step<Request, Next>, Halt> {
        let Some(mut list) = state.list(handle)?.cloned() else { return Ok(Step::Done(Answer::new(FALSE))) };
        let size = [width.0, height.0].map(i32::cast_unsigned);
        if list.size == size {
            return Ok(Step::Done(Answer::new(FALSE)));
        }
        (list.size, list.count) = (size, 0);
        list.untouched = list.grain != Grain::Screen;
        let mut script = Script::default();
        let mut slot = None;
        if solid_width(&list).is_ok() {
            for bitmap in Strips::of(&list).bitmaps() {
                script.push(Cmd::Delete(bitmap));
            }
            strips(&mut script, list.grain, list.mask.is_some(), size, list.capacity.saturating_add(SPARE));
            slot = Some(0);
        }
        let noted = (width.0 < 0 || height.0 < 0).then_some(Noted::Parameter);
        Ok(keep(script, "ImageList_SetIconSize", handle, Stored { list: Box::new(list), slot, value: TRUE, noted }))
    }
}
