//! 並びの画像からアイコンを作る関数 (ImageList_GetIcon)。
//!
//! 日本語版の Windows 実機 (comctl32 5.82、guest/imagereplace.golden) で測った決まり:
//! - 色の面は画像の画素を画面の色の形へ写したもの、マスクの面は並びのマスクの画素 (マスクの無い並びは全て透けない)。熱点は中央。
//! - 無い番号と NULL の並びは NULL で、最後のエラーは変えない。

use sake_gdi32_core::strip::{Grain, Place, Stamp};
use sake_geom::Size;
use sake_winapi::args::{Flags, ImageList, Index};
use sake_core::end::Broken;
use sake_winapi::error::WinError;
use sake_winapi::step::{Answer, Halt, Operation, Step};
use sake_save::Save;

use crate::cases::Comctl32Case;
use crate::imagelist::Lists;
use crate::imagelist::ink::{Request, Script, Strips, Told};
use crate::imagelist::making::stamp;
use crate::layout::frame;

/// ImageList_GetIcon で測った描き方の印 (ILD_NORMAL と ILD_TRANSPARENT)。
const STYLES: [u32; 2] = [0, 1];

/// アイコンを作り終えた続き。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Faced;

/// `ImageList_GetIcon(並び, 番号, 印)`。画像の色の面とマスクの面から作ったアイコンを返す。プロセスで初めてアイコンを作るときだけ
/// 最後のエラーを 0 にする。
pub struct GetIcon;

impl Operation for GetIcon {
    type Args = (ImageList, Index, Flags);
    type State<'a> = Lists<'a>;
    type Ask = Request;
    type Next = Faced;

    fn start(state: Lists<'_>, (handle, index, style): Self::Args) -> Result<Step<Request, Faced>, Halt> {
        let Some(list) = state.list(handle)? else { return Ok(Step::Done(Answer::new(0))) };
        if index.0 >= list.count {
            return Ok(Step::Done(Answer::new(0)));
        }
        if !STYLES.contains(&style.0) {
            return Err(Halt::Refused(Comctl32Case::IconStyle.into()));
        }
        let [width, height] = list.size;
        let size = Size { width, height };
        let (from, extent) = frame(index.0, list.size);
        let place = Place { to: sake_geom::Point { x: 0, y: 0 }, size: extent, from };
        let strips = Strips::of(list);
        let mut script = Script::default();
        let color = script.make(Grain::Screen, size);
        stamp(&mut script, color, strips.image, place, Stamp::Copy);
        let mask = script.make(Grain::Mono, size);
        if let Some(strip) = strips.mask {
            stamp(&mut script, mask, strip, place, Stamp::Copy);
            // 背景の色のある並びの透ける画素は帯に色があるので、アイコンの色の面では 0 にする。
            stamp(&mut script, color, mask, Place { to: sake_geom::Point { x: 0, y: 0 }, size: extent, from: sake_geom::Point { x: 0, y: 0 } }, Stamp::Without);
        }
        let ask = script.faces("ImageList_GetIcon", size, color, mask);
        Ok(Step::Ask(ask, Faced))
    }

    fn resume(state: Lists<'_>, Faced: Faced, told: Told) -> Result<Step<Request, Faced>, Halt> {
        match told {
            Told::Made(icon) => {
                let first = !std::mem::replace(state.extracted, true);
                Ok(Step::Done(if first { Answer::fail(WinError::code::<0>(), icon) } else { Answer::new(icon) }))
            }
            Told::Ran(_) | Told::Shape(_) | Told::Handle(_) | Told::Surveyed(_) | Told::Pixels(_) | Told::Icon(_) => Err(Halt::Broken(Broken::State("アイコンの答え"))),
        }
    }
}

