//! 画像の数を置き、重ねの画像を置く。

use sake_winapi::args::{ImageList, Index};
use sake_winapi::step::{Answer, Halt, Step};

use super::next::{Next, Stored};
use super::{Begin, broken, regrow, solid_width};
use crate::cases::Comctl32Case;
use crate::imagelist::ink::{Request, Script};
use crate::imagelist::overlay::{OVERLAYS, Overlay, bounds};
use crate::imagelist::{List, Lists};
use crate::layout::frame;

/// Win32 の TRUE。
const TRUE: u32 = 1;
/// Win32 の FALSE。
const FALSE: u32 = 0;
/// 置ける画像の数の上限 (番号は 16 ビット)。
const MOST: u32 = 0xFFFF;

/// `ImageList_SetImageCount(並び, 数)`。
///
/// 並びが NULL なら FALSE。他は画像の数を置いて TRUE。減らしても帯の画素は残り、増やして帯が足りなければ画素が 0 の帯へ写し替える。
/// 最後のエラーは変えない。65535 を超える数は扱わない。
pub struct SetImageCount;

impl Begin for SetImageCount {
    type Args = (ImageList, Index);

    fn begin(state: Lists<'_>, (handle, count): Self::Args) -> Result<Step<Request, Next>, Halt> {
        let Some(mut list) = state.list(handle)?.cloned() else { return Ok(Step::Done(Answer::new(FALSE))) };
        if count.0 > MOST {
            return Err(Halt::Refused(Comctl32Case::ImageCountSize.into()));
        }
        let mut script = Script::default();
        let mut slot = None;
        if count.0 > list.capacity {
            solid_width(&list)?;
            slot = Some(u32::try_from(script.made()).map_err(|_| broken("帯の番号"))?);
            regrow(&mut script, &mut list, count.0);
        }
        list.count = count.0;
        Ok(Step::Ask(script.run("ImageList_SetImageCount"), Next::Store(handle.0, Stored { list: Box::new(list), slot, value: TRUE, noted: None })))
    }
}

/// `ImageList_SetOverlayImage(並び, 画像の番号, 重ねの番号)`。
///
/// 並びが NULL かマスクが無く、画像の番号が数の外か、重ねの番号が 1..=15 の外なら FALSE。他は覚えて TRUE。最後のエラーは変えない。
/// 透けない画素の無い画像は扱わない。
pub struct SetOverlayImage;

impl Begin for SetOverlayImage {
    type Args = (ImageList, Index, Index);

    fn begin(state: Lists<'_>, (handle, image, number): Self::Args) -> Result<Step<Request, Next>, Halt> {
        let Some(list) = state.list(handle)? else { return Ok(Step::Done(Answer::new(FALSE))) };
        let Some(mask) = list.mask else { return Ok(Step::Done(Answer::new(FALSE))) };
        if image.0 >= list.count || !(1..=OVERLAYS).contains(&number.0) {
            return Ok(Step::Done(Answer::new(FALSE)));
        }
        let ((x, y), (width, height)) = frame(image.0, list.size);
        let ask = Request::Pixels { api: "ImageList_SetOverlayImage", bitmap: mask, area: [x, y, width, height] };
        Ok(Step::Ask(ask, Next::Overlaid { handle: handle.0, image: image.0, number: number.0 }))
    }
}

/// 読んだマスクから矩形を測って覚える。
pub(crate) fn overlaid(state: Lists<'_>, (handle, image, number): (u32, u32, u32), mask: &[Option<u32>]) -> Result<Step<Request, Next>, Halt> {
    let list = state.lists.get_mut(&handle).ok_or(broken("重ねを置く並び"))?;
    let bounds = bounds(mask, list.size[0]).ok_or(Halt::Refused(Comctl32Case::HollowOverlay.into()))?;
    let list: &mut List = list;
    list.overlays.insert(number, Overlay { image, bounds });
    Ok(Step::Done(Answer::new(TRUE)))
}
