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
pub static APIS: [Api; 4] = [
    api!("gdi32", "GetStockObject", get_stock_object, 1),
    api!("gdi32", "GetObjectType", get_object_type, 1),
    api!("gdi32", "GetObjectA", get_object_a, 3),
    api!("gdi32", "GetCurrentObject", get_current_object, 2),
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
const OBJ_REGION: u32 = 8;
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
    // 借りたオブジェクトの型紙の枝から抜けると Flux が止まるので、種類を値にしてから分ける。
    let kind = win.gdi.get(Hgdi(object)).map(kind_of);
    if object == 0 && kind.is_none() {
        return win.fail(env, at.thread, WinError::INVALID_HANDLE, 0);
    }
    match kind {
        None => Err(unsupported(API, "NULL 以外の GDI のオブジェクトでない値")),
        Some(None) => Err(unsupported(API, "画面とウィンドウの DC")),
        Some(Some(kind)) => Ok(Reply::Return(kind)),
    }
}

/// # 契約
/// - 前: なし
/// - 拒む: NULL でも DC でもないハンドル、ビットマップの無い DC のビットマップなら `End`
/// - 後: NULL の DC は ERROR_INVALID_HANDLE で 0。他は選んでいるオブジェクトのハンドル: ペン 1、ブラシ 2、パレット 5 (メモリ DC は既定のパレットを返す)、フォント 6、ビットマップ 7 (メモリ DC は既定の 1x1 もハンドルを返す)。領域 8 や他の種類は 0。最後のエラーは変えない @test(sake::gditext gditext::the_gditext_scenario_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — 最後のエラーを書く途中で止まる
fn get_current_object(win: &mut Windows, env: &mut Env<'_>, at: At, [dc, kind]: [u32; 2]) -> Result<Reply, End> {
    const API: &str = "GetCurrentObject";
    if dc == 0 {
        return win.fail(env, at.thread, WinError::INVALID_HANDLE, 0);
    }
    // 実機は DC でないハンドルをエラーを変えずに 0 とする (membad プローブの getcurobj.brush)。
    let Some(state) = win.gdi.dc_ref(Hgdi(dc)) else {
        return Ok(Reply::Return(0));
    };
    let handle = match kind {
        OBJ_PEN => state.pen.0,
        OBJ_BRUSH => state.brush.0,
        OBJ_PAL => state.palette.0,
        OBJ_FONT => state.font.0,
        OBJ_BITMAP => match state.bitmap() {
            Some(bitmap) => bitmap.0,
            None => return Err(unsupported(API, "ビットマップの無い DC")),
        },
        _ => 0,
    };
    Ok(Reply::Return(handle))
}

/// GetObjectType の種類。画面とウィンドウの DC (測っていない) は `None`。
///
/// # 契約
/// - 前: なし
/// - 拒む: 画面とウィンドウの DC なら `None`
/// - 後: オブジェクトの GetObjectType の種類 @test(the_stock_scenario_translated_matches_windows)
fn kind_of(object: &Object) -> Option<u32> {
    match object {
        Object::Pen(..) => Some(OBJ_PEN),
        Object::Brush(..) => Some(OBJ_BRUSH),
        Object::Palette(_) => Some(OBJ_PAL),
        Object::Font(..) => Some(OBJ_FONT),
        Object::Bitmap(..) => Some(OBJ_BITMAP),
        Object::ColorSpace => Some(OBJ_COLORSPACE),
        Object::Region(_) => Some(OBJ_REGION),
        Object::Dc(dc) => match dc.state.surface {
            Surface::Bitmap(_) => Some(OBJ_MEMDC),
            Surface::Screen | Surface::Window(_) => None,
        },
    }
}

/// # 契約
/// - 前: なし
/// - 拒む: DC・選んだまま消したペン・GDI のオブジェクトでない値、種類ごとの測っていない大きさ (ブラシは 1 から 7、DIB は 24 以外と NULL、装置のビットマップは NULL、フォントは 28 より小さいか 124 より大きい、色空間は 0 と 124 以外)、書けない出力先なら `End`
/// - 後: ブラシは LOGBRUSH を大きさの分まで書いて 12 (NULL も 12)。ペンは `pen_object`、フォントは `font_object`、パレットは `palette_object`。既定のビットマップは 24 より小さければ 0、他は BITMAP を書いて 24 (NULL も 24)。DIB は大きさ 24 で BITMAP (型 0、幅、正の高さ、行の幅、planes 1 とビット数、画素の場所) を書いて 24。装置のビットマップは `device_bitmap_object`。既定の色空間は 0 と ERROR_INSUFFICIENT_BUFFER @test(the_stock_scenario_translated_matches_windows) @test(the_gdi_scenario_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — 書く途中で止まる
fn get_object_a(win: &mut Windows, env: &mut Env<'_>, at: At, [object, size, out]: [u32; 3]) -> Result<Reply, End> {
    const API: &str = "GetObjectA";
    // 借りたオブジェクトの型紙の枝から抜けると Flux が止まるので、写した値にしてから分ける。
    let words = match win.gdi.get(Hgdi(object)).map_or(Shape::NotObject, shape_of) {
        // 実機は DC のハンドルを ERROR_INVALID_HANDLE で 0 とし、オブジェクトでない値 (NULL・ゴミ) をエラーを変えずに 0 で返す (membad プローブの objtype.dc_as_obj/garbage_obj/null_obj)。
        Shape::NotObject if win.gdi.dc_ref(Hgdi(object)).is_some() => return win.fail(env, at.thread, WinError::INVALID_HANDLE, 0),
        Shape::NotObject => return Ok(Reply::Return(0)),
        Shape::DeletedPen => return Err(unsupported(API, "選んだまま消したペン")),
        Shape::DeletedFont => return Err(unsupported(API, "消したフォント")),
        Shape::Pen(pen) => return pen::pen_object(win, env, at, pen, size, out),
        Shape::Font(font) => return font::font_object(win, env, at, &font, size, out),
        Shape::Palette(entries) => return palette::palette_object(win, env, at, &entries, size, out),
        Shape::Brush(brush) => return brush_object(win, env, at, brush, size, out),
        // 実機は領域を ERROR_INVALID_HANDLE で 0 とする — GetObjectA は領域を扱わない (membad プローブの objtype.rgn_as_obj)。
        Shape::Region => return win.fail(env, at.thread, WinError::INVALID_HANDLE, 0),
        Shape::ColorSpace if MEASURED_COLORSPACE.contains(&size) => return win.fail(env, at.thread, WinError::INSUFFICIENT_BUFFER, 0),
        Shape::ColorSpace => return Err(unsupported(API, "既定の色空間に 0 と 124 以外の大きさ")),
        Shape::DefaultBitmap => return default_bitmap_object(win, env, at, size, out),
        Shape::Device(words) => return device_bitmap_object(win, env, at, &words, size, out),
        Shape::Bitmap(words) => words,
    };
    if out == 0 {
        if size == 0 {
            // 出力先が NULL で大きさ 0 なら、何も書かずに BITMAP の大きさを返す (gdi.golden の dib565.getobject)。
            return Ok(Reply::Return(BITMAP_LEN));
        }
        return Err(unsupported(API, "出力先が NULL で 0 でない大きさ"));
    }
    if size != BITMAP_LEN {
        return Err(unsupported(API, "DIB に BITMAP 以外の大きさ (DIBSECTION など)"));
    }
    if let Err(reply) = write_words(win, env, at, &words, out)? {
        return Ok(reply);
    }
    Ok(Reply::Return(BITMAP_LEN))
}

/// GetObjectA が書くものの形 (オブジェクトから写した値)。
enum Shape {
    /// DC か GDI のオブジェクトでない値。
    NotObject,
    /// DC に選んだまま消したペン。
    DeletedPen,
    /// 消したフォント。
    DeletedFont,
    /// ペン。
    Pen(pen::Pen),
    /// フォント。
    Font(font::Font),
    /// 論理パレットの項目。
    Palette(Vec<u32>),
    /// ブラシ。
    Brush(Brush),
    /// 既定の色空間。
    ColorSpace,
    /// 領域 (GetObjectA は測っていない)。
    Region,
    /// 既定のビットマップ。
    DefaultBitmap,
    /// DIB の BITMAP の 6 語。
    Bitmap([u32; 6]),
    /// 装置のビットマップの BITMAP の 6 語。
    Device([u32; 6]),
}

/// オブジェクトの GetObjectA の形。
///
/// # 契約
/// - 前: なし
/// - 後: オブジェクトから写した、GetObjectA が書くものの形。DC と選んだまま消したペンは断る使い方 @test(the_stock_scenario_translated_matches_windows) @test(the_gdi_scenario_matches_windows)
fn shape_of(object: &Object) -> Shape {
    match object {
        Object::Dc(_) => Shape::NotObject,
        Object::Pen(_, Life::Deleted) => Shape::DeletedPen,
        Object::Pen(pen, Life::Live) => Shape::Pen(*pen),
        Object::Font(font, Life::Live) => Shape::Font(*font),
        Object::Font(_, Life::Deleted) => Shape::DeletedFont,
        Object::Palette(entries) => Shape::Palette(entries.clone()),
        Object::Brush(brush, _) => Shape::Brush(brush.clone()),
        Object::ColorSpace => Shape::ColorSpace,
        Object::Bitmap(Bitmap::Default, _) => Shape::DefaultBitmap,
        // 高さは向きに関わらず正 (Windows 実機)。DIB の行の幅は 4 バイトの境へ揃えた DIB の行の幅。
        Object::Bitmap(Bitmap::Dib(dib), _) => {
            let layout = dib.layout;
            Shape::Bitmap([0, layout.width(), layout.height(), layout.stride(), u32::from(layout.depth().bits()) << 16 | 1, dib.bits.get()])
        }
        Object::Bitmap(Bitmap::Device(bitmap), _) => Shape::Device(device::object(bitmap)),
        Object::Region(_) => Shape::Region,
    }
}

/// 語をゲストへ書く。
///
/// # 契約
/// - 前: なし
/// - 拒む: 書けない出力先なら `End`
/// - 後: `words` をリトルエンディアンで `out` へ書いた @test(the_stock_scenario_translated_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — 書く途中で止まる
fn write_words(win: &Windows, env: &mut Env<'_>, at: At, words: &[u32], out: u32) -> Result<Result<(), Reply>, End> {
    let bytes: Vec<u8> = words.iter().flat_map(|word| word.to_le_bytes()).collect();
    // 実機は書けない出力先を ERROR_NOACCESS で 0 とする (違反を起こさない — membad プローブの getobj.out_ro/out_edge)。
    if !write_guest(win, env, out, &bytes)? {
        return Ok(Err(win.fail(env, at.thread, WinError::NOACCESS, 0)?));
    }
    Ok(Ok(()))
}

/// GetObjectA の既定のビットマップ。
///
/// # 契約
/// - 前: なし
/// - 拒む: 書けない出力先なら `End`
/// - 後: 出力先が NULL なら 24。大きさが 24 より小さければ何も書かずに 0。他は測った BITMAP を書いて 24 (最後のエラーは変えない) @test(the_stock_scenario_translated_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — 書く途中で止まる
fn default_bitmap_object(win: &Windows, env: &mut Env<'_>, at: At, size: u32, out: u32) -> Result<Reply, End> {
    if out == 0 {
        return Ok(Reply::Return(BITMAP_LEN));
    }
    if size < BITMAP_LEN {
        return Ok(Reply::Return(0));
    }
    if let Err(reply) = write_words(win, env, at, &super::DEFAULT_BITMAP_OBJECT, out)? {
        return Ok(reply);
    }
    Ok(Reply::Return(BITMAP_LEN))
}

/// GetObjectA の装置のビットマップ。
///
/// # 契約
/// - 前: なし
/// - 拒む: 出力先が NULL、書けない出力先なら `End`
/// - 後: 大きさが 24 より小さければ何も書かずに 0。他は (DIBSECTION の 84 なども) BITMAP の 24 バイトだけを書いて 24。どちらも最後のエラーは変えない (guest/devbitmap.golden の object.size*) @test(sake::devbitmap devbitmap::the_default_host_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — 書く途中で止まる
fn device_bitmap_object(win: &Windows, env: &mut Env<'_>, at: At, words: &[u32; 6], size: u32, out: u32) -> Result<Reply, End> {
    if out == 0 {
        return Err(unsupported("GetObjectA", "出力先が NULL"));
    }
    if size < BITMAP_LEN {
        return Ok(Reply::Return(0));
    }
    if let Err(reply) = write_words(win, env, at, words, out)? {
        return Ok(reply);
    }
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
fn brush_object(win: &Windows, env: &mut Env<'_>, at: At, brush: Brush, size: u32, out: u32) -> Result<Reply, End> {
    if out == 0 {
        return Ok(Reply::Return(LOGBRUSH_LEN));
    }
    if size < MEASURED_BRUSH {
        return Err(unsupported("GetObjectA", "ブラシに 8 より小さい大きさ"));
    }
    let words = match brush {
        Brush::Solid(color) => [0, color, 0],
        Brush::Hollow => [1, 0, 0],
        Brush::Hatch(color, style) => [2, color, style],
        Brush::Dib { .. } | Brush::DibPalette { .. } => [5, 0, 0],
    };
    let bytes: Vec<u8> = words.iter().flat_map(|word| word.to_le_bytes()).zip(0..size).map(|(byte, _)| byte).collect();
    // 実機は書けない出力先を ERROR_NOACCESS で 0 とする (membad プローブの getobj.out_ro/out_edge)。
    if !write_guest(win, env, out, &bytes)? {
        return win.fail(env, at.thread, WinError::NOACCESS, 0);
    }
    Ok(Reply::Return(LOGBRUSH_LEN))
}
