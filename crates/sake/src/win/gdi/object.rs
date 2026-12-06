//! オブジェクトを問う関数: GetStockObject・GetObjectType・GetObjectA。
//!
//! 全て Windows 実機 (guest/stock.golden・guest/gdi.golden・guest/palette.golden) で測った。標準のオブジェクトの
//! 中身は build.rs が guest/stock.golden から作る (`stock_objects`)。GetObjectA の大きさの規則は種類ごとに違う:
//! ブラシは大きさの分まで (12 バイトまで) 書いて常に 12、ペンは 16 より小さければ何も書かずに 0、既定の
//! ビットマップは 24 より小さければ何も書かずに 0、フォントは 28 から 124 までの大きさをそのまま返す、既定の色空間は
//! 0 と ERROR_INSUFFICIENT_BUFFER。

use super::api::write_guest;
use super::{Bitmap, Brush, Hgdi, Life, Object, Surface, device, font, palette, pen};
use crate::end::End;
use crate::win::api::{Api, At, api, unsupported};
use crate::win::error::WinError;
use crate::win::{Env, Reply, Windows};

/// オブジェクトを問う関数。
pub static APIS: [Api; 3] = [
    api!("gdi32", "GetStockObject", get_stock_object, 1),
    api!("gdi32", "GetObjectType", get_object_type, 1),
    api!("gdi32", "GetObjectA", get_object_a, 3),
];

/// BITMAP の大きさ。
const BITMAP_LEN: u32 = 24;
/// LOGBRUSH の大きさ。
const LOGBRUSH_LEN: u32 = 12;
/// ブラシの GetObjectA で測った最も小さい大きさ。
const MEASURED_BRUSH: u32 = 8;
/// 既定の色空間の GetObjectA で測った大きさ (NULL の 0 と 124)。
const MEASURED_COLORSPACE: [u32; 2] = [0, 124];
/// GetObjectType の種類。
const OBJ_PEN: u32 = 1;
const OBJ_BRUSH: u32 = 2;
const OBJ_PAL: u32 = 5;
const OBJ_FONT: u32 = 6;
const OBJ_BITMAP: u32 = 7;
const OBJ_MEMDC: u32 = 10;
const OBJ_COLORSPACE: u32 = 14;

/// # 契約
/// - 前: なし
/// - 拒む: 測っていない番号なら `End`
/// - 後: 標準のオブジェクトのハンドル。NULL を返すと測った番号 (-1・9・0x7FFFFFFF) は 0。最後のエラーは変えない @test(the_stock_scenario_translated_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
fn get_stock_object(win: &mut Windows, _: &mut Env<'_>, _: At, [index]: [u32; 1]) -> Result<Reply, End> {
    if win.gdi.absent_stock(index) {
        return Ok(Reply::Return(0));
    }
    let handle = win.gdi.stock(index).ok_or(unsupported("GetStockObject", "測っていない番号"))?;
    Ok(Reply::Return(handle.0))
}

/// # 契約
/// - 前: なし
/// - 拒む: NULL 以外の GDI のオブジェクトでない値、画面とウィンドウの DC なら `End`
/// - 後: ペン 1 (選んだまま消したものも)、ブラシ 2、パレット 5、フォント 6、ビットマップ 7、メモリ DC 10、色空間 14。NULL は 0 と ERROR_INVALID_HANDLE。最後のエラーは他では変えない @test(the_stock_scenario_translated_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — 最後のエラーを書く途中で止まる
fn get_object_type(win: &mut Windows, env: &mut Env<'_>, at: At, [object]: [u32; 1]) -> Result<Reply, End> {
    const API: &str = "GetObjectType";
    let kind = match win.gdi.get(Hgdi(object)) {
        None if object == 0 => return win.fail(env, at.thread, WinError::INVALID_HANDLE, 0),
        None => return Err(unsupported(API, "NULL 以外の GDI のオブジェクトでない値")),
        Some(Object::Pen(..)) => OBJ_PEN,
        Some(Object::Brush(_)) => OBJ_BRUSH,
        Some(Object::Palette(_)) => OBJ_PAL,
        Some(Object::Font(_)) => OBJ_FONT,
        Some(Object::Bitmap(..)) => OBJ_BITMAP,
        Some(Object::ColorSpace) => OBJ_COLORSPACE,
        Some(Object::Dc(dc)) => match dc.surface {
            Surface::Bitmap(_) => OBJ_MEMDC,
            Surface::Screen | Surface::Window(_) => return Err(unsupported(API, "画面とウィンドウの DC")),
        },
    };
    Ok(Reply::Return(kind))
}

/// # 契約
/// - 前: なし
/// - 拒む: DC・選んだまま消したペン・GDI のオブジェクトでない値、種類ごとの測っていない大きさ (ブラシは 1 から 7、既定でないビットマップは 24 以外と NULL、フォントは 28 より小さいか 124 より大きい、色空間は 0 と 124 以外)、書けない出力先なら `End`
/// - 後: ブラシは LOGBRUSH を大きさの分まで書いて 12 (NULL も 12)。ペンは `pen_object`、フォントは `font_object`、パレットは `palette_object`。既定のビットマップは 24 より小さければ 0、他は BITMAP を書いて 24 (NULL も 24)。DIB と装置のビットマップは大きさ 24 で BITMAP (型 0、幅、正の高さ、行の幅、planes 1 とビット数、画素の場所) を書いて 24。既定の色空間は 0 と ERROR_INSUFFICIENT_BUFFER @test(the_stock_scenario_translated_matches_windows) @test(the_gdi_scenario_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — 書く途中で止まる
fn get_object_a(win: &mut Windows, env: &mut Env<'_>, at: At, [object, size, out]: [u32; 3]) -> Result<Reply, End> {
    const API: &str = "GetObjectA";
    let words = match win.gdi.get(Hgdi(object)) {
        None | Some(Object::Dc(_)) => return Err(unsupported(API, "DC か GDI のオブジェクトでない値")),
        Some(Object::Pen(_, Life::Deleted)) => return Err(unsupported(API, "選んだまま消したペン")),
        Some(Object::Pen(pen, Life::Live)) => return pen::pen_object(win, env, *pen, size, out),
        Some(Object::Font(font)) => return font::font_object(win, env, font, size, out),
        Some(Object::Palette(entries)) => return palette::palette_object(win, env, entries, size, out),
        Some(Object::Brush(brush)) => return brush_object(win, env, *brush, size, out),
        Some(Object::ColorSpace) if MEASURED_COLORSPACE.contains(&size) => return win.fail(env, at.thread, WinError::INSUFFICIENT_BUFFER, 0),
        Some(Object::ColorSpace) => return Err(unsupported(API, "既定の色空間に 0 と 124 以外の大きさ")),
        Some(Object::Bitmap(Bitmap::Default, _)) => return default_bitmap_object(win, env, size, out),
        // 高さは向きに関わらず正 (Windows 実機)。DIB の行の幅は 4 バイトの境へ揃えた DIB の行の幅。
        Some(Object::Bitmap(Bitmap::Dib(dib), _)) => {
            let layout = dib.layout;
            [0, layout.width(), layout.height(), layout.stride(), u32::from(layout.depth().bits()) << 16 | 1, dib.bits.get()]
        }
        Some(Object::Bitmap(Bitmap::Device { width, height }, _)) => device::object(*width, *height),
    };
    if out == 0 {
        return Err(unsupported(API, "出力先が NULL"));
    }
    if size != BITMAP_LEN {
        return Err(unsupported(API, "BITMAP 以外の大きさ (DIBSECTION など)"));
    }
    write_words(win, env, &words, out)?;
    Ok(Reply::Return(BITMAP_LEN))
}

/// 語をゲストへ書く。
///
/// # 契約
/// - 前: なし
/// - 拒む: 書けない出力先なら `End`
/// - 後: `words` をリトルエンディアンで `out` へ書いた @test(the_stock_scenario_translated_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — 書く途中で止まる
fn write_words(win: &Windows, env: &mut Env<'_>, words: &[u32], out: u32) -> Result<(), End> {
    let bytes: Vec<u8> = words.iter().flat_map(|word| word.to_le_bytes()).collect();
    if !write_guest(win, env, out, &bytes)? {
        return Err(unsupported("GetObjectA", "書けない出力先"));
    }
    Ok(())
}

/// GetObjectA の既定のビットマップ。
///
/// # 契約
/// - 前: なし
/// - 拒む: 書けない出力先なら `End`
/// - 後: 出力先が NULL なら 24。大きさが 24 より小さければ何も書かずに 0。他は測った BITMAP を書いて 24 (最後のエラーは変えない) @test(the_stock_scenario_translated_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — 書く途中で止まる
fn default_bitmap_object(win: &Windows, env: &mut Env<'_>, size: u32, out: u32) -> Result<Reply, End> {
    if out == 0 {
        return Ok(Reply::Return(BITMAP_LEN));
    }
    if size < BITMAP_LEN {
        return Ok(Reply::Return(0));
    }
    write_words(win, env, &super::DEFAULT_BITMAP_OBJECT, out)?;
    Ok(Reply::Return(BITMAP_LEN))
}

/// GetObjectA のブラシ: LOGBRUSH (型、色、ハッチ) を大きさの分まで書く。
///
/// # 契約
/// - 前: なし
/// - 拒む: 1 から 7 の大きさ、書けない出力先なら `End`
/// - 後: 出力先が NULL なら 12。他は LOGBRUSH の 12 バイトを大きさの分まで書いて 12 (最後のエラーは変えない) @test(the_stock_scenario_translated_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — 書く途中で止まる
fn brush_object(win: &Windows, env: &mut Env<'_>, brush: Brush, size: u32, out: u32) -> Result<Reply, End> {
    if out == 0 {
        return Ok(Reply::Return(LOGBRUSH_LEN));
    }
    if size < MEASURED_BRUSH {
        return Err(unsupported("GetObjectA", "ブラシに 8 より小さい大きさ"));
    }
    let words = match brush {
        Brush::Solid(color) => [0, color.colorref(), 0],
        Brush::Hollow => [1, 0, 0],
    };
    let bytes: Vec<u8> = words.iter().flat_map(|word| word.to_le_bytes()).zip(0..size).map(|(byte, _)| byte).collect();
    if !write_guest(win, env, out, &bytes)? {
        return Err(unsupported("GetObjectA", "書けない出力先"));
    }
    Ok(Reply::Return(LOGBRUSH_LEN))
}
