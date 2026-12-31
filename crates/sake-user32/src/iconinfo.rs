//! GetIconInfo: カーソルとアイコンの熱点と面を、新しいビットマップに写し取る。
//!
//! 規則は全て Windows 実機 (guest/iconinfo.golden) で測った。白黒のカーソルは AND の面の下に XOR の面を続けた高さ二倍の
//! hbmMask だけで、hbmColor は NULL。色のカーソルは AND の面の hbmMask と、上の 8 ビットが 0 の 32 ビットの hbmColor。
//! アルファを持つカーソル (guest/d3d8cursor.golden) の hbmColor は、画素のアルファも持つ。
//! CreateIconIndirect の絵 (guest/iconmade.golden) も、渡した面の行の数と、色の面の上の 8 ビットを保つ。
//! 呼ぶたびに別のビットマップで、消すのは呼び出し側。矢印 (IDC_ARROW) の色の面は Windows の絵なので大きさだけを持ち、
//! 画素に触れる関数は gdi32 が止める ([`sake_gdi32::Bitmap::Artwork`])。

use sake::win::args::Hicon;
use super::User;
use super::cursor::{ARROW, Cursor, Hcursor, Xor};
use super::picture::Picture;
use sake::end::End;
use sake::guest::le_bytes;
use sake::win::Reply;
use sake::win::abi::{self, Guest};
use sake::win::portable::IconInfoOut;
use sake::win::api::{Api, FALSE, TRUE, unsupported};
use crate::cases::User32Case;
use sake::win::ctx::Ctx;
use sake::win::geom::Size;
use sake_user32_core::icon::{expanded, plane_len, tinted};
use sake::win::error::WinError;
use sake_gdi32::packed::Pixels;
use sake_gdi32::surface::Rgb;

/// カーソルの面を読む関数。
pub static APIS: [Api; 1] = [
    row!(User32, "GetIconInfo", portable get_icon_info),
];

/// IDC_ARROW。
const IDC_ARROW: u32 = 32512;
/// システムの矢印の幅と高さ (画素)。
const ARROW_SIDE: u32 = 32;
/// システムの矢印の大きさ。
const ARROW_SIZE: Size<u32> = Size { width: ARROW_SIDE, height: ARROW_SIDE };
/// 矢印の AND の面の、上から 19 行。残りの行は全て 1 (guest/iconinfo.golden の arrow)。
const ARROW_MASK: [[u8; 4]; 19] = [
    [0x3F, 0xFF, 0xFF, 0xFF],
    [0x1F, 0xFF, 0xFF, 0xFF],
    [0x0F, 0xFF, 0xFF, 0xFF],
    [0x07, 0xFF, 0xFF, 0xFF],
    [0x03, 0xFF, 0xFF, 0xFF],
    [0x01, 0xFF, 0xFF, 0xFF],
    [0x00, 0xFF, 0xFF, 0xFF],
    [0x00, 0x7F, 0xFF, 0xFF],
    [0x00, 0x3F, 0xFF, 0xFF],
    [0x00, 0x1F, 0xFF, 0xFF],
    [0x00, 0x0F, 0xFF, 0xFF],
    [0x00, 0x0F, 0xFF, 0xFF],
    [0x00, 0x0F, 0xFF, 0xFF],
    [0x00, 0x7F, 0xFF, 0xFF],
    [0x00, 0x7F, 0xFF, 0xFF],
    [0x08, 0x3F, 0xFF, 0xFF],
    [0x18, 0x3F, 0xFF, 0xFF],
    [0xFC, 0x3F, 0xFF, 0xFF],
    [0xFC, 0x3F, 0xFF, 0xFF],
];

/// 写し取った面。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Colors {
    /// 白黒のカーソル: hbmColor は NULL。
    None,
    /// 色の面の画素と、アルファを持つカーソルなら各画素の上の 8 ビット。
    Drawn(Pixels),
    /// Windows の絵。
    Artwork,
}

/// GetIconInfo の答えの元。
#[derive(Debug, PartialEq, Eq)]
pub struct Planes {
    /// アイコンか (カーソルなら偽)。
    icon: bool,
    /// ホットスポット。
    hot: (i32, i32),
    /// カーソルの幅と高さ。
    pub size: (u32, u32),
    /// hbmMask の高さ (白黒は AND と XOR の面を合わせたもの)。
    tall: u32,
    /// hbmMask の画素。
    pub mask: Vec<Rgb>,
    /// hbmColor の中身。
    pub colors: Colors,
}

/// 作ったカーソル `cursor` の写し。
///
/// # 契約
/// - 後: 白黒は AND の画素の後に XOR の画素、色のカーソルは AND の画素と色。アルファを持つカーソルの色は上の 8 ビットも持つ @test(sake::guests d3d8cursor::the_default_host_matches_windows) @test(sake::guests iconinfo::the_default_host_matches_windows) @test(a_mono_cursor_stacks_its_planes)
fn planes_of(cursor: &Cursor) -> Planes {
    let (width, height) = cursor.size;
    let mut tall = height;
    let mut mask = expanded(&cursor.and, Size { width, height });
    let colors = match &cursor.xor {
        Xor::Mono(xor) => {
            let rows = sake_user32_core::masks::Grown { base: height, by: u32::from(cursor.odd) }.total();
            tall = sake_user32_core::masks::Grown { base: height, by: rows }.total();
            mask.extend(expanded(xor, Size { width, height: rows }));
            Colors::None
        }
        Xor::Color(texels) => Colors::Drawn(Pixels { colors: tinted(texels), spare: None }),
        Xor::Solid(texels) => Colors::Drawn(Pixels { colors: tinted(texels), spare: Some(texels.iter().map(|texel| texel.to_be_bytes()[0]).collect()) }),
    };
    Planes { icon: false, hot: cursor.hot, size: cursor.size, tall, mask, colors }
}

/// システムの矢印の写し。
///
/// # 契約
/// - 後: 熱点 (0, 0)、32x32 の AND の画素、Windows の絵の色の面 @test(sake::guests iconinfo::the_default_host_matches_windows)
fn arrow() -> Planes {
    let mut plane = ARROW_MASK.concat();
    plane.resize(plane_len(ARROW_SIZE), 0xFF);
    Planes { icon: false, hot: (0, 0), size: (ARROW_SIDE, ARROW_SIDE), tall: ARROW_SIDE, mask: expanded(&plane, ARROW_SIZE), colors: Colors::Artwork }
}

/// ハンドル `handle` のカーソルの写し。
///
/// # 契約
/// - 拒む: 始めの今のカーソル、IDC_ARROW でないシステムのカーソル、像を読んでいないアイコン、消える印のついたカーソルは、その違い @test(undrawn_pictures_are_refused)
/// - 後: 作ったカーソルか CreateIconIndirect のアイコンか資源のカーソルか矢印ならその写し、無いハンドルなら `None` @test(sake::guests iconinfo::the_default_host_matches_windows)
pub fn copied(user: &User, handle: Hcursor) -> Result<Option<Planes>, User32Case> {
    if user.cursors.doomed.contains(&handle) {
        return Err(User32Case::UncreatedOrDyingCursor);
    }
    if let Some(cursor) = user.cursors.drawn(handle) {
        return Ok(Some(planes_of(cursor)));
    }
    if let Some(Picture::Indirect(icon)) = user.cursors.picture(handle) {
        return Ok(Some(Planes { icon: true, ..planes_of(icon) }));
    }
    if handle.0 == super::icons::system_cursor(IDC_ARROW) {
        return Ok(Some(arrow()));
    }
    if handle == ARROW || super::icons::is_shared(handle) || user.cursors.undrawn(handle) || user.caption_icons.is_made(handle.0) {
        return Err(User32Case::SystemCursorPlanes);
    }
    Ok(None)
}

/// ICONINFO にアイコンなら 1、カーソルなら 0 の印、熱点、新しい hbmMask と hbmColor (白黒のカーソルは NULL) を書いて TRUE。最後のエラーは変えない。無いハンドルは何も書かずに ERROR_INVALID_CURSOR_HANDLE で FALSE。
#[flux_rs::spec(fn(&mut Ctx<User>, (Hicon, IconInfoOut)) -> Result<Reply, End>)]
fn get_icon_info(ctx: &mut Ctx<'_, '_, User>, (icon, info): (Hicon, IconInfoOut)) -> Result<Reply, End> {
    const API: &str = "GetIconInfo";
    let Some(planes) = copied(ctx.dll(), Hcursor(icon.0)).map_err(|case| unsupported(API, case))? else {
        return ctx.fail(WinError::INVALID_CURSOR_HANDLE, FALSE);
    };
    let (width, height) = planes.size;
    let mask = super::needs::mono_bitmap(ctx, width, planes.tall, planes.mask)?;
    let color = match planes.colors {
        Colors::None => 0,
        Colors::Drawn(pixels) => super::needs::packed_bitmap(ctx, width, height, pixels)?,
        Colors::Artwork => super::needs::artwork_bitmap(ctx, width, height)?,
    };
    let words = [u32::from(planes.icon), planes.hot.0.cast_unsigned(), planes.hot.1.cast_unsigned(), mask, color];
    let bytes: Vec<u8> = info.encoded(&le_bytes(&words)).map_err(|lost| End::Unsupported(sake::end::Unsupported::Wide { api: API, lost }))?;
    abi::write_bytes(ctx.core().process, ctx.env(), info.at(), &bytes).or_unsupported(API, User32Case::UnwritableOut)?;
    Ok(Reply::Return(TRUE))
}


#[cfg(test)]
mod tests;
