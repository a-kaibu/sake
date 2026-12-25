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

use sake::end::End;
use sake::guest::host_len;
use sake::win::Reply;
use sake::win::api::{Api, api, unsupported};
use sake::win::args::{Hicon, ImageList, Index};
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::state;
use sake_num::Clamped;
use sake_raster::gdi::iconfit::{fitted, masked};
use sake_gdi32::Hgdi;
use sake_gdi32::draw::{Grain, Place, Side, Stamp, over};
use sake_gdi32::packed::Pixels;
use sake_gdi32::surface::{Depth, Rgb, from_raw, to_raw};
use sake_user32::cursor::Hcursor;
use sake_user32::iconinfo::{Colors, Planes};

use super::list_of;
use super::making::{CLR_NONE, NOT_ADDED, frame, make_room, under};
use crate::cases::Comctl32Case;
use crate::{Comctl32, needs};

/// アイコンの関数。
pub static APIS: [Api; 1] = [
    api!(Comctl32, "ImageList_ReplaceIcon", image_list_replace_icon),
];

const BLACK: Rgb = Rgb { red: 0, green: 0, blue: 0 };
const WHITE: Rgb = Rgb { red: 255, green: 255, blue: 255 };

/// 画像 `count` 枚の並びの、番号 `index` の求める枠。
///
/// # 契約
/// - 拒む: -1 でなく数の外の番号なら `None`
/// - 後: -1 なら終わりの次の枠、他は `index` @kani(imagelist_slots) @test(sake::guests iconlist::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (比べるだけ)
#[flux_rs::spec(fn(u32, u32) -> Option<u32>)]
pub(super) const fn slot(index: u32, count: u32) -> Option<u32> {
    if index == u32::MAX {
        Some(count)
    } else if index < count {
        Some(index)
    } else {
        None
    }
}

/// 上の 8 ビットを掛けた色の画素。
///
/// # 契約
/// - 後: 上の 8 ビット a に対して各色が `色 * a / 255` (切り捨て)。上の 8 ビットは変えない @kani(imagelist_icon_scaled) @test(sake::guests iconlist::the_default_host_matches_windows)
///
/// 篩型で絞らない: 画素の値はどれでも (掛けて割るだけ)
pub(super) fn scaled(color: [u8; 4]) -> [u8; 4] {
    let [blue, green, red, top] = color;
    let part = |value: u8| u8::clamped(u32::from(value).saturating_mul(u32::from(top)) / 255);
    [part(blue), part(green), part(red), top]
}

/// 背景の色 `back` の上に描いたアイコンの画素 (青・緑・赤・上の 8 ビット)。`clear` はマスクの透ける画素、`covering` は上の 8 ビットのある色の面。
///
/// # 契約
/// - 後: `covering` なら `color` を上の 8 ビットの割合で `back` に重ねた画素。他は、透ける画素なら `back` と `color` の排他的論理和、透けなければ `color` @kani(imagelist_icon_over) @test(sake::guests iconback::the_default_host_matches_windows)
///
/// 篩型で絞らない: 画素の値はどれでも (重ねるだけ)
pub(super) fn painted(color: [u8; 4], clear: bool, covering: bool, back: [u8; 4]) -> [u8; 4] {
    if covering {
        return over(color, back);
    }
    if !clear {
        return color;
    }
    (u32::from_le_bytes(color) ^ u32::from_le_bytes(back)).to_le_bytes()
}

/// 形 `grain` の帯に色 `color` を置いて読み戻した色。
///
/// # 契約
/// - 拒む: 色表の要る形は `None`
/// - 後: 16 ビットの帯なら各色を 5 ビットへ丸めて広げた色、他は `color` @test(sake::guests iconback::the_default_host_matches_windows)
///
/// 篩型で絞らない: 色はどの値でも (丸めるだけ)
fn held(color: Rgb, grain: Grain) -> Option<Rgb> {
    match grain {
        Grain::Section(Depth::Rgb555) => from_raw(to_raw(color, Depth::Rgb555, &[])?, Depth::Rgb555, &[]),
        Grain::Section(_) | Grain::Screen | Grain::Mono => Some(color),
    }
}

/// アイコン `icon` の色の面の画素 (青・緑・赤・上の 8 ビット)。色の面が無ければ、マスクの下の半分 (XOR の面)。
///
/// # 契約
/// - 拒む: Windows の絵のアイコンは `None`
/// - 後: 上の行からの、絵の大きさの数の画素 @test(sake::guests iconlist::the_default_host_matches_windows)
///
/// 篩型で絞らない: 参照だけ
fn colors_of(icon: &Planes) -> Option<Vec<[u8; 4]>> {
    let bytes = |color: &Rgb, top: u8| [color.blue, color.green, color.red, top];
    match &icon.colors {
        Colors::Artwork => None,
        Colors::None => {
            let area = host_len(icon.size.0.saturating_mul(icon.size.1));
            Some(icon.mask.iter().skip(area).take(area).map(|color| bytes(color, 0)).collect())
        }
        Colors::Drawn(Pixels { colors, spare }) => {
            let top = |at: usize| spare.as_ref().and_then(|spare| spare.get(at)).copied().unwrap_or(0);
            Some(colors.iter().enumerate().map(|(at, color)| bytes(color, top(at))).collect())
        }
    }
}

/// `ImageList_ReplaceIcon(並び, 番号, アイコン)`。
///
/// # 契約
/// - 拒む: [`list_of`] と [`make_room`] の拒むもの、像を読んでいないアイコン、Windows の絵のアイコンは `Unsupported`、写せない帯は `End`
/// - 後: 番号が -1 なら終わりに足し、他はその画像を置き換えて、画像の番号を返す。並びが NULL か、番号が -1 でなく数の外なら -1 (最後のエラーは変えない)。無いアイコンなら -1 と ERROR_INVALID_CURSOR_HANDLE @test(sake::guests iconlist::the_default_host_matches_windows) @test(sake::guests iconback::the_default_host_matches_windows) @test(sake::guests iconsize::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 帯を替えた後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Comctl32>, (ImageList, Index, Hicon)) -> Result<Reply, End>)]
fn image_list_replace_icon(ctx: &mut Ctx<'_, '_, Comctl32>, (handle, index, icon): (ImageList, Index, Hicon)) -> Result<Reply, End> {
    const API: &str = "ImageList_ReplaceIcon";
    let Some(mut list) = list_of(ctx, API, handle.0)? else { return Ok(Reply::Return(NOT_ADDED)) };
    let Some(planes) = needs::icon_planes(ctx, API, Hcursor(icon.0))? else {
        return ctx.fail(WinError::INVALID_CURSOR_HANDLE, NOT_ADDED);
    };
    let Some(at) = slot(index.0, list.count) else { return Ok(Reply::Return(NOT_ADDED)) };
    let [width, height] = list.size;
    let mut colors = colors_of(&planes).ok_or(unsupported(API, Comctl32Case::IconArtwork))?;
    let mut mask: Vec<Rgb> = planes.mask.iter().take(colors.len()).copied().collect();
    if planes.size != (width, height) {
        let from = (host_len(planes.size.0), host_len(planes.size.1));
        let to = (host_len(width), host_len(height));
        let fit = |plane: &[Rgb]| {
            let clear: Vec<bool> = plane.iter().map(|color| color.red != 0).collect();
            masked(&clear, from, to).into_iter().map(|clear| if clear { WHITE } else { BLACK }).collect::<Vec<Rgb>>()
        };
        mask = fit(&mask);
        colors = if matches!(planes.colors, Colors::None) {
            let xor: Vec<Rgb> = colors.iter().map(|&[blue, green, red, _]| Rgb { red, green, blue }).collect();
            fit(&xor).iter().map(|color| [color.blue, color.green, color.red, 0]).collect()
        } else {
            fitted(&colors, from, to)
        };
        ctx.set_last_error(WinError::INVALID_HANDLE)?;
    }
    let covering = colors.iter().any(|&[_, _, _, top]| top != 0);
    let paletted = matches!(list.grain, Grain::Section(Depth::Indexed1 | Depth::Indexed4));
    if covering && paletted {
        return Err(unsupported(API, Comctl32Case::AlphaIconOnPalette));
    }
    if covering {
        for color in &mut colors {
            *color = scaled(*color);
        }
    }
    if list.background != CLR_NONE && !paletted {
        // 16 ビットの並びは、背景の色をその形へ置いた後の色に重ねる。
        let Rgb { red, green, blue } = held(under(list.background), list.grain).ok_or(state("画像の並びの背景の色"))?;
        for (color, cover) in colors.iter_mut().zip(&mask) {
            *color = painted(*color, cover.red != 0, covering, [blue, green, red, 0]);
        }
    }
    if at == list.count {
        make_room(ctx, API, &mut list, 1)?;
        list.count = list.count.saturating_add(1);
    }
    list.untouched = false;
    let pixels = Pixels { colors: colors.iter().map(|&[blue, green, red, _]| Rgb { red, green, blue }).collect(), spare: Some(colors.iter().map(|&[_, _, _, top]| top).collect()) };
    let picture = needs::color_bitmap(ctx, width, height, pixels)?;
    lay(ctx, API, list.image, picture, at, list.size)?;
    if let Some(strip) = list.mask {
        let cover = needs::mask_bitmap(ctx, width, height, Pixels { colors: mask, spare: None })?;
        lay(ctx, API, strip, cover, at, list.size)?;
    }
    ctx.dll_mut().lists.insert(handle.0, list);
    Ok(Reply::Return(at))
}

/// ビットマップ `picture` を帯 `strip` の画像 `index` の枠へ写し、`picture` を消す。
///
/// # 契約
/// - 拒む: 写せないビットマップは `End`
/// - 後: 枠の画素が `picture` の画素で、`picture` は無い @test(sake::guests iconlist::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 写した後で止まる
///
/// 篩型で絞らない: 番号はどの値でも (帯の外は変えない)
fn lay(ctx: &mut Ctx<'_, '_, Comctl32>, api: &'static str, strip: Hgdi, picture: Hgdi, index: u32, size: [u32; 2]) -> Result<(), End> {
    let (to, size) = frame(index, size);
    needs::stamp_strip(ctx, api, Side::Bitmap(strip), Side::Bitmap(picture), Place { to, size, from: (0, 0) }, Stamp::Copy)?;
    needs::delete_bitmap(ctx, picture)
}
