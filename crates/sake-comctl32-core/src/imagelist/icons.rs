//! 画像の並びへアイコンを足し、置き換える関数 (ImageList_ReplaceIcon)。
//!
//! 日本語版の Windows 実機 (comctl32 5.82、guest/iconlist.golden・guest/iconback.golden) で測った決まり:
//! - 並びと大きさの違うアイコンは、色の面とマスクを伸縮してから足す (規則は sake_raster の iconfit、guest/iconsize.golden)。色の面の
//!   無いアイコンは XOR の半分もマスクと同じに伸縮する。
//! - 上の 8 ビットのある色の面は、全ての画素の色に上の 8 ビット / 255 を掛けて (切り捨て) から使う (0 の画素は黒)。16 色の並びへ
//!   足すのは Windows がディザをかけるので扱わない。
//! - 背景の色の無い並びへは、その色の面とマスクを写す (ImageList_Add と違い、透ける画素を 0 にしない)。
//! - 16 色の並びは背景の色があっても、背景の色の無い並びと同じに写す。
//! - 背景の色のある他の並びへは、その色の上に描いたアイコンを写す: 上の 8 ビットのある色の面はその割合で重ね (マスクは使わない)、
//!   無い面は、マスクの透ける画素に背景の色と色の面の排他的論理和、他に色の面を置く。
//! - 足した後の ImageList_Add は、並びに初めて足すときの最後のエラーにしない。
//! - 最後のエラーは、無いアイコンの ERROR_INVALID_CURSOR_HANDLE と、大きさの違うアイコンを足したときの ERROR_INVALID_HANDLE の他は
//!   変えない (guest/imageicon.golden)。

use sake_core::end::Broken;
use sake_gdi32_core::blend::{Cells, Formula};
use sake_gdi32_core::packed::Pixels;
use sake_gdi32_core::strip::{Grain, Place, Stamp};
use sake_gdi32_core::surface::{Depth, Rgb, from_raw, to_raw};
use sake_geom::Size;
use sake_num::{Absent, OrAbsent};
use sake_winapi::args::{Hicon, ImageList, Index};
use sake_winapi::error::WinError;
use sake_winapi::step::{Answer, Halt, Operation, Step};

use crate::cases::Comctl32Case;
use crate::imagelist::ink::{Bitmap, Cmd, Colors, Glyph, Request, Script, Strips, Told};
use crate::imagelist::making::{self, NOT_ADDED, Next, Noted, Stored, make_room, stamp};
use crate::imagelist::{List, Lists};
use crate::layout::{Images, area, frame};
use crate::pixels::{Back, CLR_NONE, scaled, under, xored};

#[cfg(test)]
mod tests;

const BLACK: Rgb = Rgb { red: 0, green: 0, blue: 0 };
const WHITE: Rgb = Rgb { red: 255, green: 255, blue: 255 };

/// アイコンの画素の覆い方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cover {
    /// 上の 8 ビットのある色の面。
    Alpha,
    /// マスクが透けない画素。
    Solid,
    /// マスクが透ける画素。
    Clear,
}

/// 背景の上に描くアイコンの画素。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Dab {
    /// 色の面の画素 (青・緑・赤・上の 8 ビット)。
    pub color: [u8; 4],
    /// 覆い方。
    pub cover: Cover,
    /// 背景の画素。
    pub back: [u8; 4],
}

/// 背景の色 `back` の上に描いたアイコンの画素 (青・緑・赤・上の 8 ビット)。
///
/// # 契約
/// - 後: `Alpha` なら `color` を上の 8 ビットの割合で `back` に重ねた画素。他は、透ける画素なら `back` と `color` の排他的論理和、透けなければ `color` @kani(imagelist_icon_over) @test(sake::guests iconback::the_default_host_matches_windows)
#[must_use]
pub fn painted(Dab { color, cover, back }: Dab) -> [u8; 4] {
    if cover == Cover::Alpha {
        return Formula::Covered(0xFF).mixed(Cells { source: color, target: back }).absent(Absent::Omitted, back);
    }
    if cover == Cover::Solid {
        return color;
    }
    xored(color, Back(back))
}

/// 形 `grain` の帯に色 `color` を置いて読み戻した色。色表の要る形は `None`。
fn held(color: Rgb, grain: Grain) -> Option<Rgb> {
    match grain {
        Grain::Section(Depth::Rgb555) => from_raw(to_raw(color, Depth::Rgb555, &[])?, Depth::Rgb555, &[]),
        Grain::Section(_) | Grain::Screen | Grain::Mono => Some(color),
    }
}

/// 起こらないはずの状態。
const fn broken(what: &'static str) -> Halt {
    Halt::Broken(Broken::State(what))
}

/// 長さ。
fn length(value: u32) -> Result<usize, Halt> {
    usize::try_from(value).map_err(|_| broken("アイコンの大きさ"))
}

/// アイコンの色の面の画素 (青・緑・赤・上の 8 ビット)。色の面が無ければ、マスクの下の半分 (XOR の面)。Windows の絵は `None`。
fn colors_of(icon: &Glyph) -> Result<Option<Vec<[u8; 4]>>, Halt> {
    let bytes = |color: &Rgb, top: u8| [color.blue, color.green, color.red, top];
    Ok(match &icon.colors {
        Colors::Artwork => None,
        Colors::None => {
            let area = length(area(Size::from([icon.size.width, icon.size.height])))?;
            Some(icon.mask.iter().skip(area).take(area).map(|color| bytes(color, 0)).collect())
        }
        Colors::Drawn(Pixels { colors, spare }) => {
            let top = |at: usize| spare.as_ref().and_then(|spare| spare.get(at)).copied().absent(Absent::Unset, 0);
            Some(colors.iter().enumerate().map(|(at, color)| bytes(color, top(at))).collect())
        }
    })
}

/// 並びの大きさに合わせた、色の面とマスク。
struct Fitted {
    colors: Vec<[u8; 4]>,
    mask: Vec<Rgb>,
    resized: bool,
}

/// アイコンの面を大きさ `size` にする。
fn fit(icon: &Glyph, size: [u32; 2]) -> Result<Fitted, Halt> {
    let [width, height] = size;
    let mut colors = colors_of(icon)?.ok_or(Halt::Refused(Comctl32Case::IconArtwork.into()))?;
    let mut mask: Vec<Rgb> = icon.mask.iter().take(colors.len()).copied().collect();
    let resized = icon.size != Size { width, height };
    if resized {
        let from = Size { width: length(icon.size.width)?, height: length(icon.size.height)? };
        let to = Size { width: length(width)?, height: length(height)? };
        let scale = |plane: &[Rgb]| {
            let clear: Vec<bool> = plane.iter().map(|color| color.red != 0).collect();
            sake_raster::gdi::iconfit::masked(&clear, from, to).into_iter().map(|clear| if clear { WHITE } else { BLACK }).collect::<Vec<Rgb>>()
        };
        mask = scale(&mask);
        colors = if matches!(icon.colors, Colors::None) {
            let xor: Vec<Rgb> = colors.iter().map(|&[blue, green, red, _]| Rgb { red, green, blue }).collect();
            scale(&xor).iter().map(|color| [color.blue, color.green, color.red, 0]).collect()
        } else {
            sake_raster::gdi::iconfit::fitted(&colors, from, to)
        };
    }
    Ok(Fitted { colors, mask, resized })
}

/// 並びに置く画素にする。
fn settled(mut fitted: Fitted, list: &List) -> Result<Fitted, Halt> {
    let covering = fitted.colors.iter().any(|&[_, _, _, top]| top != 0);
    let paletted = matches!(list.grain, Grain::Section(Depth::Indexed1 | Depth::Indexed4));
    if covering && paletted {
        return Err(Halt::Refused(Comctl32Case::AlphaIconOnPalette.into()));
    }
    if covering {
        for color in &mut fitted.colors {
            *color = scaled(*color);
        }
    }
    if list.background != CLR_NONE && !paletted {
        // 16 ビットの並びは、背景の色をその形へ置いた後の色に重ねる。
        let Rgb { red, green, blue } = held(under(list.background), list.grain).ok_or(broken("画像の並びの背景の色"))?;
        for (color, cover) in fitted.colors.iter_mut().zip(&fitted.mask) {
            let kind = if covering {
                Cover::Alpha
            } else if cover.red != 0 {
                Cover::Clear
            } else {
                Cover::Solid
            };
            *color = painted(Dab { color: *color, cover: kind, back: [blue, green, red, 0] });
        }
    }
    Ok(fitted)
}

/// ビットマップ `picture` を帯の画像 `index` の枠へ写し、`picture` を消す手順。
fn lay(script: &mut Script, strip: Bitmap, picture: Bitmap, index: u32, size: [u32; 2]) {
    let (to, size) = frame(index, size);
    stamp(script, strip, picture, Place { to, size, from: sake_geom::Point { x: 0, y: 0 } }, Stamp::Copy);
    script.push(Cmd::Delete(picture));
}

/// 写し取った面を並びの `index` 番目 (-1 なら終わり) に置く手順。
fn replace(state: &Lists<'_>, handle: ImageList, index: u32, icon: &Glyph) -> Result<Step<Request, Next>, Halt> {
    let mut list = state.list(handle)?.ok_or(broken("置き換える並び"))?.clone();
    let Some(at) = Images(list.count).slot(index) else { return Ok(Step::Done(Answer::new(NOT_ADDED))) };
    let [width, height] = list.size;
    let fitted = fit(icon, list.size)?;
    let resized = fitted.resized;
    let Fitted { colors, mask, .. } = settled(fitted, &list)?;
    let mut script = Script::default();
    let mut slot = None;
    let mut held = Strips::of(&list);
    if at == list.count {
        if let Some(strips) = make_room(&mut script, &mut list, 1) {
            held = strips;
            slot = Some(0);
        }
        list.count = list.count.saturating_add(1);
    }
    list.untouched = false;
    let pixels = Pixels { colors: colors.iter().map(|&[blue, green, red, _]| Rgb { red, green, blue }).collect(), spare: Some(colors.iter().map(|&[_, _, _, top]| top).collect()) };
    let picture = script.made_by(Cmd::Color { size: Size { width, height }, pixels });
    lay(&mut script, held.image, picture, at, list.size);
    if let Some(strip) = held.mask {
        let cover = script.made_by(Cmd::Monochrome { size: Size { width, height }, colors: mask });
        lay(&mut script, strip, cover, at, list.size);
    }
    let stored = Stored { list: Box::new(list), slot, value: at, noted: resized.then_some(Noted::Handle) };
    Ok(Step::Ask(script.run("ImageList_ReplaceIcon"), Next::Store(handle.0, stored)))
}

/// `ImageList_ReplaceIcon(並び, 番号, アイコン)`。
///
/// 番号が -1 なら終わりに足し、他はその画像を置き換えて、画像の番号を返す。並びが NULL か、番号が -1 でなく数の外なら -1 (最後の
/// エラーは変えない)。無いアイコンなら -1 と ERROR_INVALID_CURSOR_HANDLE。
pub struct ReplaceIcon;

impl Operation for ReplaceIcon {
    type Args = (ImageList, Index, Hicon);
    type State<'a> = Lists<'a>;
    type Ask = Request;
    type Next = Next;

    fn start(state: Lists<'_>, (handle, index, icon): Self::Args) -> Result<Step<Request, Next>, Halt> {
        if state.list(handle)?.is_none() {
            return Ok(Step::Done(Answer::new(NOT_ADDED)));
        }
        let ask = Request::Icon { api: "ImageList_ReplaceIcon", icon: icon.0 };
        Ok(Step::Ask(ask, Next::Icon { handle: handle.0, index: index.0 }))
    }

    fn resume(state: Lists<'_>, rest: Next, told: Told) -> Result<Step<Request, Next>, Halt> {
        match (rest, told) {
            (Next::Icon { handle, index }, Told::Icon(Some(glyph))) => replace(&state, ImageList(handle), index, &glyph),
            (Next::Icon { .. }, Told::Icon(None)) => Ok(Step::Done(Answer::fail(WinError::INVALID_CURSOR_HANDLE, NOT_ADDED))),
            (rest, told) => making::resume(state, rest, told),
        }
    }
}
