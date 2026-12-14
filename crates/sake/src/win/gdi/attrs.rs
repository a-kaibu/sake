//! DC の属性とブラシ (gdi32 の `SetBkColor`・`SetBkMode`・`SetTextColor`・`SetBrushOrgEx`・`GetBrushOrgEx`・`MoveToEx`・
//! `GetCurrentPositionEx`・`CreateBrushIndirect`・`UnrealizeObject`, guest/dcstate.golden)。
//!
//! 属性は値を確かめずに覚え、前の値を返す。NULL の DC は ERROR_INVALID_HANDLE で失敗の値を返す。

use super::api::dc_ref_of;
use super::brush::solid_brush;
use super::{Attributes, Hgdi, Object};
use crate::end::End;
use crate::win::api::{Api, At, FALSE, TRUE, api, read_bytes, unsupported, write_guest};
use crate::win::error::WinError;
use crate::win::{Env, Reply, Windows, state};

/// DC の属性とブラシの関数。
pub static APIS: [Api; 26] = [
    api!("gdi32", "SetBkColor", set_bk_color, 2),
    api!("gdi32", "GetBkColor", get_bk_color, 1),
    api!("gdi32", "GetTextColor", get_text_color, 1),
    api!("gdi32", "GetBkMode", get_bk_mode, 1),
    api!("gdi32", "GetROP2", get_rop2, 1),
    api!("gdi32", "GetStretchBltMode", get_stretch_blt_mode, 1),
    api!("gdi32", "GetPolyFillMode", get_poly_fill_mode, 1),
    api!("gdi32", "SetBkMode", set_bk_mode, 2),
    api!("gdi32", "SetStretchBltMode", set_stretch_blt_mode, 2),
    api!("gdi32", "SetPolyFillMode", set_poly_fill_mode, 2),
    api!("gdi32", "SetROP2", set_rop2, 2),
    api!("gdi32", "SetTextColor", set_text_color, 2),
    api!("gdi32", "SetBrushOrgEx", set_brush_org_ex, 4),
    api!("gdi32", "GetBrushOrgEx", get_brush_org_ex, 2),
    api!("gdi32", "MoveToEx", move_to_ex, 4),
    api!("gdi32", "GetCurrentPositionEx", get_current_position_ex, 2),
    api!("gdi32", "CreateBrushIndirect", create_brush_indirect, 1),
    api!("gdi32", "UnrealizeObject", unrealize_object, 1),
    api!("gdi32", "SetTextAlign", set_text_align, 2),
    api!("gdi32", "GetTextAlign", get_text_align, 1),
    api!("gdi32", "SetTextCharacterExtra", set_text_character_extra, 2),
    api!("gdi32", "GetTextCharacterExtra", get_text_character_extra, 1),
    api!("gdi32", "SetArcDirection", set_arc_direction, 2),
    api!("gdi32", "SaveDC", save_dc, 1),
    api!("gdi32", "RestoreDC", restore_dc, 2),
    api!("gdi32", "GetArcDirection", get_arc_direction, 1),
];

/// CLR_INVALID。
const CLR_INVALID: u32 = 0xFFFF_FFFF;
/// BS_SOLID・BS_NULL。
const BS_SOLID: u32 = 0;
const BS_NULL: u32 = 1;
/// NULL_BRUSH の番号。
const NULL_BRUSH: u32 = 5;

/// 属性の一つ: 値の属性 (背景の色・形、文字の色) と点の属性 (ブラシの原点、ペンの位置)。
#[derive(Clone, Copy, Debug)]
enum Value {
    Background,
    Mode,
    Text,
    Stretch,
    Polyfill,
    Rop2,
    Align,
}

#[derive(Clone, Copy, Debug)]
enum Point {
    BrushOrigin,
    Position,
}

/// # 契約
/// - 前: なし
/// - 後: 属性の中の `which` の欄
/// - 変える: attributes
/// - 失敗: 何も変えない
fn value_of(attributes: &mut Attributes, which: Value) -> &mut u32 {
    match which {
        Value::Background => &mut attributes.background,
        Value::Mode => &mut attributes.mode,
        Value::Text => &mut attributes.text,
        Value::Stretch => &mut attributes.stretch,
        Value::Polyfill => &mut attributes.polyfill,
        Value::Rop2 => &mut attributes.rop2,
        Value::Align => &mut attributes.align,
    }
}

/// # 契約
/// - 前: なし
/// - 後: 属性の中の `which` の欄
/// - 変える: attributes
/// - 失敗: 何も変えない
fn point_of(attributes: &mut Attributes, which: Point) -> &mut [i32; 2] {
    match which {
        Point::BrushOrigin => &mut attributes.brush_origin,
        Point::Position => &mut attributes.position,
    }
}

/// 値の属性を `value` にして前の値を返す。
///
/// # 契約
/// - 前: なし
/// - 拒む: NULL でも DC でもないハンドルなら `Unsupported`
/// - 後: NULL の DC は ERROR_INVALID_HANDLE で `fail`。他は属性を `value` にして前の値。最後のエラーは変えない @test(sake::dcstate dcstate::the_default_host_matches_windows)
/// - 変える: env, win.gdi
/// - 失敗: 変えうる env — 最後のエラーを書く途中で止まる
fn set_value(win: &mut Windows, env: &mut Env<'_>, at: At, api: &'static str, [dc, value]: [u32; 2], which: Value, fail: u32) -> Result<Reply, End> {
    if dc == 0 {
        return win.fail(env, at.thread, WinError::INVALID_HANDLE, fail);
    }
    // 実機は DC でないハンドルを ERROR_INVALID_HANDLE で失敗の値とする (membad プローブの settextcolor.brush)。
    if win.gdi.dc_ref(Hgdi(dc)).is_none() {
        return win.fail(env, at.thread, WinError::INVALID_HANDLE, fail);
    }
    let current = win.gdi.dc_state_mut(Hgdi(dc)).ok_or(state("DC が無い"))?;
    let slot = value_of(&mut current.attributes, which);
    let previous = *slot;
    *slot = value;
    Ok(Reply::Return(previous))
}

/// # 契約
/// - 前: なし
/// - 拒む: `set_value` の拒むもの
/// - 後: 背景の色を (確かめずに) 替えて前の色。NULL の DC は ERROR_INVALID_HANDLE で CLR_INVALID @test(sake::dcstate dcstate::the_default_host_matches_windows)
/// - 変える: env, win.gdi
/// - 失敗: 変えうる env — `set_value` に従う
fn set_bk_color(win: &mut Windows, env: &mut Env<'_>, at: At, args: [u32; 2]) -> Result<Reply, End> {
    set_value(win, env, at, "SetBkColor", args, Value::Background, CLR_INVALID)
}

/// 値の属性を読んで返す。
///
/// # 契約
/// - 前: なし
/// - 拒む: NULL でも DC でもないハンドルなら `Unsupported`
/// - 後: NULL の DC は ERROR_INVALID_HANDLE で `fail`。他は属性の値。最後のエラーは変えない
/// - 変える: env
/// - 失敗: 変えうる env — 最後のエラーを書く途中で止まる
fn get_value(win: &mut Windows, env: &mut Env<'_>, at: At, api: &'static str, [dc]: [u32; 1], which: Value, fail: u32) -> Result<Reply, End> {
    if dc == 0 {
        return win.fail(env, at.thread, WinError::INVALID_HANDLE, fail);
    }
    // 実機は DC でないハンドル (ブラシなど型の違う本物のハンドル) をエラーを変えずに失敗の値とする (membad プローブの textcolor.brush・rop2.brush)。
    let Some(current) = win.gdi.dc_ref(Hgdi(dc)) else {
        return Ok(Reply::Return(fail));
    };
    Ok(Reply::Return(*value_of_readonly(&current.attributes, which)))
}

/// # 契約
/// - 前: なし
/// - 後: 属性の `which` の値 (読むだけ)
fn value_of_readonly(attributes: &Attributes, which: Value) -> &u32 {
    match which {
        Value::Background => &attributes.background,
        Value::Mode => &attributes.mode,
        Value::Text => &attributes.text,
        Value::Stretch => &attributes.stretch,
        Value::Polyfill => &attributes.polyfill,
        Value::Rop2 => &attributes.rop2,
        Value::Align => &attributes.align,
    }
}

/// # 契約
/// - 前: なし
/// - 拒む: `get_value` の拒むもの
/// - 後: 背景の色。NULL の DC は ERROR_INVALID_HANDLE で CLR_INVALID
/// - 変える: env
/// - 失敗: 変えうる env — `get_value` に従う
fn get_bk_color(win: &mut Windows, env: &mut Env<'_>, at: At, args: [u32; 1]) -> Result<Reply, End> {
    get_value(win, env, at, "GetBkColor", args, Value::Background, CLR_INVALID)
}

/// # 契約
/// - 前: なし
/// - 拒む: `get_value` の拒むもの
/// - 後: 文字の色。NULL の DC は ERROR_INVALID_HANDLE で CLR_INVALID
/// - 変える: env
/// - 失敗: 変えうる env — `get_value` に従う
fn get_text_color(win: &mut Windows, env: &mut Env<'_>, at: At, args: [u32; 1]) -> Result<Reply, End> {
    get_value(win, env, at, "GetTextColor", args, Value::Text, CLR_INVALID)
}

/// # 契約
/// - 前: なし
/// - 拒む: `get_value` の拒むもの
/// - 後: 背景の形。NULL の DC は ERROR_INVALID_HANDLE で 0
/// - 変える: env
/// - 失敗: 変えうる env — `get_value` に従う
fn get_bk_mode(win: &mut Windows, env: &mut Env<'_>, at: At, args: [u32; 1]) -> Result<Reply, End> {
    get_value(win, env, at, "GetBkMode", args, Value::Mode, 0)
}

/// # 契約
/// - 前: なし
/// - 拒む: `get_value` の拒むもの
/// - 後: ペンの混ぜ方。NULL の DC は ERROR_INVALID_HANDLE で 0
/// - 変える: env
/// - 失敗: 変えうる env — `get_value` に従う
fn get_rop2(win: &mut Windows, env: &mut Env<'_>, at: At, args: [u32; 1]) -> Result<Reply, End> {
    get_value(win, env, at, "GetROP2", args, Value::Rop2, 0)
}

/// # 契約
/// - 前: なし
/// - 拒む: `get_value` の拒むもの
/// - 後: 伸縮のモード。NULL の DC は ERROR_INVALID_HANDLE で 0
/// - 変える: env
/// - 失敗: 変えうる env — `get_value` に従う
fn get_stretch_blt_mode(win: &mut Windows, env: &mut Env<'_>, at: At, args: [u32; 1]) -> Result<Reply, End> {
    get_value(win, env, at, "GetStretchBltMode", args, Value::Stretch, 0)
}

/// # 契約
/// - 前: なし
/// - 拒む: `get_value` の拒むもの
/// - 後: 多角形の塗りの形。NULL の DC は ERROR_INVALID_HANDLE で 0
/// - 変える: env
/// - 失敗: 変えうる env — `get_value` に従う
fn get_poly_fill_mode(win: &mut Windows, env: &mut Env<'_>, at: At, args: [u32; 1]) -> Result<Reply, End> {
    get_value(win, env, at, "GetPolyFillMode", args, Value::Polyfill, 0)
}

/// # 契約
/// - 前: なし
/// - 拒む: `set_value` の拒むもの
/// - 後: 背景の形を (0 や 3 も確かめずに) 替えて前の形。NULL の DC は ERROR_INVALID_HANDLE で 0 @test(sake::dcstate dcstate::the_default_host_matches_windows)
/// - 変える: env, win.gdi
/// - 失敗: 変えうる env — `set_value` に従う
fn set_bk_mode(win: &mut Windows, env: &mut Env<'_>, at: At, args: [u32; 2]) -> Result<Reply, End> {
    set_value(win, env, at, "SetBkMode", args, Value::Mode, 0)
}

/// # 契約
/// - 前: なし
/// - 拒む: `set_value` の拒むもの
/// - 後: 伸縮の形を (確かめずに) 替えて前の形。NULL の DC は ERROR_INVALID_HANDLE で 0 @test(sake::gdistr gdistr::the_gdistr_scenario_matches_windows)
/// - 変える: env, win.gdi
/// - 失敗: 変えうる env — `set_value` に従う
fn set_stretch_blt_mode(win: &mut Windows, env: &mut Env<'_>, at: At, args: [u32; 2]) -> Result<Reply, End> {
    set_value(win, env, at, "SetStretchBltMode", args, Value::Stretch, 0)
}

/// # 契約
/// - 前: なし
/// - 拒む: `set_value` の拒むもの
/// - 後: 多角形の塗りの形を (確かめずに) 替えて前の形。NULL の DC は ERROR_INVALID_HANDLE で 0 @test(sake::gdipoly gdipoly::the_gdipoly_scenario_matches_windows)
/// - 変える: env, win.gdi
/// - 失敗: 変えうる env — `set_value` に従う
fn set_poly_fill_mode(win: &mut Windows, env: &mut Env<'_>, at: At, args: [u32; 2]) -> Result<Reply, End> {
    set_value(win, env, at, "SetPolyFillMode", args, Value::Polyfill, 0)
}

/// # 契約
/// - 前: なし
/// - 拒む: `set_value` の拒むもの
/// - 後: ペンの混ぜ方を (確かめずに) 替えて前の形。NULL の DC は ERROR_INVALID_HANDLE で 0 @test(sake::gdiline gdiline::the_gdiline_scenario_matches_windows)
/// - 変える: env, win.gdi
/// - 失敗: 変えうる env — `set_value` に従う
fn set_rop2(win: &mut Windows, env: &mut Env<'_>, at: At, args: [u32; 2]) -> Result<Reply, End> {
    // 0 も含めてどんな値でも覚える (kikizake lines-32 の rop2-zero — 0 は白として効く)。
    set_value(win, env, at, "SetROP2", args, Value::Rop2, 0)
}

/// # 契約
/// - 前: なし
/// - 拒む: `set_value` の拒むもの
/// - 後: 文字の色を (確かめずに) 替えて前の色。NULL の DC は ERROR_INVALID_HANDLE で CLR_INVALID @test(sake::dcstate dcstate::the_default_host_matches_windows)
/// - 変える: env, win.gdi
/// - 失敗: 変えうる env — `set_value` に従う
fn set_text_color(win: &mut Windows, env: &mut Env<'_>, at: At, args: [u32; 2]) -> Result<Reply, End> {
    set_value(win, env, at, "SetTextColor", args, Value::Text, CLR_INVALID)
}

/// 点の属性を (`x`, `y`) にし、`old` が NULL でなければ前の点を書く。
///
/// # 契約
/// - 前: なし
/// - 拒む: NULL でも DC でもないハンドルなら `Unsupported`
/// - 後: NULL の DC は ERROR_INVALID_HANDLE で FALSE。他は前の点を `old` へ書いて (書けなければアクセス違反で何も変えない) 点を替えて TRUE。最後のエラーは変えない @test(sake::dcstate dcstate::the_default_host_matches_windows)
/// - 変える: env, win
/// - 失敗: 変えうる env — 前の点か最後のエラーを書く途中で止まる
/// - 順序: 前の点を書いてから替える
fn set_point(win: &mut Windows, env: &mut Env<'_>, at: At, api: &'static str, [dc, x, y, old]: [u32; 4], which: Point) -> Result<Reply, End> {
    if dc == 0 {
        return win.fail(env, at.thread, WinError::INVALID_HANDLE, FALSE);
    }
    // 実機は DC でないハンドルを ERROR_INVALID_HANDLE で FALSE とする (membad プローブの moveto.brush_dc)。
    if win.gdi.dc_ref(Hgdi(dc)).is_none() {
        return win.fail(env, at.thread, WinError::INVALID_HANDLE, FALSE);
    }
    let mut attributes = dc_ref_of(win, api, dc)?.attributes;
    let previous = *point_of(&mut attributes, which);
    if old != 0
        && let Err(reply) = write_guest(win, env, at, old, &point_bytes(previous))?
    {
        return Ok(reply);
    }
    let current = win.gdi.dc_state_mut(Hgdi(dc)).ok_or(state("DC が無い"))?;
    *point_of(&mut current.attributes, which) = [x.cast_signed(), y.cast_signed()];
    if matches!(which, Point::Position) {
        // 破線の位相は位置を動かすと 0 に戻る (kikizake lines の style-* で測った規則)。
        current.attributes.dash = 0;
    }
    Ok(Reply::Return(TRUE))
}

/// 点の属性を `out` へ書く。
///
/// # 契約
/// - 前: なし
/// - 拒む: DC でないハンドル、NULL の出力先なら `Unsupported`
/// - 後: 点を `out` へ書いて TRUE (書けなければアクセス違反)。最後のエラーは変えない @test(sake::dcstate dcstate::the_default_host_matches_windows)
/// - 変える: env, win
/// - 失敗: 変えうる env — 書く途中で止まる
fn get_point(win: &mut Windows, env: &mut Env<'_>, at: At, api: &'static str, [dc, out]: [u32; 2], which: Point) -> Result<Reply, End> {
    // 実機は DC でないハンドルを ERROR_INVALID_PARAMETER で 0 とする (membad プローブの curpos.brush・brushorg.brush)。
    let Some(state_ref) = win.gdi.dc_ref(Hgdi(dc)) else {
        return win.fail(env, at.thread, WinError::INVALID_PARAMETER, 0);
    };
    let mut attributes = state_ref.attributes.clone();
    if out == 0 {
        return Err(unsupported(api, "NULL の出力先"));
    }
    let point = *point_of(&mut attributes, which);
    Ok(write_guest(win, env, at, out, &point_bytes(point))?.err().unwrap_or(Reply::Return(TRUE)))
}

/// # 契約
/// - 前: なし
/// - 後: POINT の 8 バイト
fn point_bytes([x, y]: [i32; 2]) -> [u8; 8] {
    let [x0, x1, x2, x3] = x.to_le_bytes();
    let [y0, y1, y2, y3] = y.to_le_bytes();
    [x0, x1, x2, x3, y0, y1, y2, y3]
}

/// # 契約
/// - 前: なし
/// - 拒む: `set_point` の拒むもの
/// - 後: ブラシの原点を替える (`set_point`) @test(sake::dcstate dcstate::the_default_host_matches_windows)
/// - 変える: env, win
/// - 失敗: 変えうる env — `set_point` に従う
fn set_brush_org_ex(win: &mut Windows, env: &mut Env<'_>, at: At, args: [u32; 4]) -> Result<Reply, End> {
    set_point(win, env, at, "SetBrushOrgEx", args, Point::BrushOrigin)
}

/// # 契約
/// - 前: なし
/// - 拒む: `get_point` の拒むもの
/// - 後: ブラシの原点を書く (`get_point`) @test(sake::dcstate dcstate::the_default_host_matches_windows)
/// - 変える: env, win
/// - 失敗: 変えうる env — `get_point` に従う
fn get_brush_org_ex(win: &mut Windows, env: &mut Env<'_>, at: At, args: [u32; 2]) -> Result<Reply, End> {
    get_point(win, env, at, "GetBrushOrgEx", args, Point::BrushOrigin)
}

/// # 契約
/// - 前: なし
/// - 拒む: `set_point` の拒むもの
/// - 後: ペンの位置を替える (`set_point`) @test(sake::dcstate dcstate::the_default_host_matches_windows)
/// - 変える: env, win
/// - 失敗: 変えうる env — `set_point` に従う
fn move_to_ex(win: &mut Windows, env: &mut Env<'_>, at: At, args: [u32; 4]) -> Result<Reply, End> {
    // パスの記録の途中なら MOVETO の点を足す (位置も替わる)
    let [dc, x, y, _old] = args;
    if super::path::is_recording(win, dc) {
        super::path::record_point(win, dc, x.cast_signed(), y.cast_signed(), super::path::PT_MOVETO);
    }
    set_point(win, env, at, "MoveToEx", args, Point::Position)
}

/// # 契約
/// - 前: なし
/// - 拒む: `get_point` の拒むもの
/// - 後: ペンの位置を書く (`get_point`) @test(sake::dcstate dcstate::the_default_host_matches_windows)
/// - 変える: env, win
/// - 失敗: 変えうる env — `get_point` に従う
fn get_current_position_ex(win: &mut Windows, env: &mut Env<'_>, at: At, args: [u32; 2]) -> Result<Reply, End> {
    get_point(win, env, at, "GetCurrentPositionEx", args, Point::Position)
}

/// # 契約
/// - 前: なし
/// - 拒む: BS_SOLID と BS_NULL 以外の形、PALETTEINDEX・PALETTERGB の色なら `Unsupported`。オブジェクトが尽きれば `Limit(Objects)`
/// - 後: BS_SOLID はその色の単色のブラシ (ハッチは覚えない) を作ってハンドルを返す。BS_NULL は標準の NULL_BRUSH のハンドル。最後のエラーは変えない。LOGBRUSH を読めなければアクセス違反 @test(sake::dcstate dcstate::the_default_host_matches_windows)
/// - 変える: env, win
/// - 失敗: 変えうる env — 読むために借りる
fn create_brush_indirect(win: &mut Windows, env: &mut Env<'_>, at: At, [brush]: [u32; 1]) -> Result<Reply, End> {
    const API: &str = "CreateBrushIndirect";
    let bytes = match read_bytes::<12>(win, env, at, brush)? {
        Ok(bytes) => bytes,
        Err(reply) => return Ok(reply),
    };
    let [s0, s1, s2, s3, c0, c1, c2, c3, ..] = bytes;
    match u32::from_le_bytes([s0, s1, s2, s3]) {
        BS_SOLID => solid_brush(win, API, u32::from_le_bytes([c0, c1, c2, c3])),
        BS_NULL => Ok(Reply::Return(win.gdi.stock(NULL_BRUSH).ok_or(state("標準の NULL_BRUSH"))?.0)),
        _ => Err(unsupported(API, "BS_SOLID と BS_NULL 以外のブラシの形")),
    }
}

/// # 契約
/// - 前: なし
/// - 拒む: `set_value` の拒むもの
/// - 後: 文字の揃えを (確かめずに) 替えて前の揃え。NULL の DC は ERROR_INVALID_HANDLE で 0xFFFFFFFF @test(sake::gditext gditext::the_gditext_scenario_matches_windows)
/// - 変える: env, win.gdi
/// - 失敗: 変えうる env — `set_value` に従う
fn set_text_align(win: &mut Windows, env: &mut Env<'_>, at: At, args: [u32; 2]) -> Result<Reply, End> {
    set_value(win, env, at, "SetTextAlign", args, Value::Align, 0xFFFF_FFFF)
}

/// # 契約
/// - 前: なし
/// - 拒む: `get_value` の拒むもの
/// - 後: 文字の揃え。NULL の DC は ERROR_INVALID_HANDLE で 0xFFFFFFFF @test(sake::gditext gditext::the_gditext_scenario_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — `get_value` に従う
fn get_text_align(win: &mut Windows, env: &mut Env<'_>, at: At, args: [u32; 1]) -> Result<Reply, End> {
    get_value(win, env, at, "GetTextAlign", args, Value::Align, 0xFFFF_FFFF)
}

/// # 契約
/// - 前: なし
/// - 拒む: `set_value` の拒むもの
/// - 後: 文字の間隔を (負も確かめずに) 替えて前の間隔。NULL の DC は ERROR_INVALID_HANDLE で 0x80000000 @test(sake::gditext gditext::the_gditext_scenario_matches_windows)
/// - 変える: env, win.gdi
/// - 失敗: 変えうる env — `set_value` に従う
fn set_text_character_extra(win: &mut Windows, env: &mut Env<'_>, at: At, [dc, extra]: [u32; 2]) -> Result<Reply, End> {
    const API: &str = "SetTextCharacterExtra";
    if dc == 0 {
        return win.fail(env, at.thread, WinError::INVALID_HANDLE, 0x8000_0000);
    }
    // 実機は DC でないハンドルを ERROR_INVALID_PARAMETER で 0x80000000 (GDI_ERROR) とする (membad プローブの settextextra.brush)。
    if win.gdi.dc_ref(Hgdi(dc)).is_none() {
        return win.fail(env, at.thread, WinError::INVALID_PARAMETER, 0x8000_0000);
    }
    let current = win.gdi.dc_state_mut(Hgdi(dc)).ok_or(state("DC が無い"))?;
    let previous = current.attributes.extra;
    current.attributes.extra = i32::from_le_bytes(extra.to_le_bytes());
    Ok(Reply::Return(u32::from_le_bytes(previous.to_le_bytes())))
}

/// # 契約
/// - 前: なし
/// - 拒む: NULL でも DC でもないハンドルなら `Unsupported`
/// - 後: 文字の間隔。NULL の DC は ERROR_INVALID_HANDLE で 0x80000000。最後のエラーは変えない @test(sake::gditext gditext::the_gditext_scenario_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — 最後のエラーを書く途中で止まる
fn get_text_character_extra(win: &mut Windows, env: &mut Env<'_>, at: At, [dc]: [u32; 1]) -> Result<Reply, End> {
    const API: &str = "GetTextCharacterExtra";
    if dc == 0 {
        return win.fail(env, at.thread, WinError::INVALID_HANDLE, 0x8000_0000);
    }
    // 実機は DC でないハンドルをエラーを変えずに 0x80000000 (GDI_ERROR) とする (membad プローブの gettextextra.brush)。
    let Some(current) = win.gdi.dc_ref(Hgdi(dc)) else {
        return Ok(Reply::Return(0x8000_0000));
    };
    Ok(Reply::Return(u32::from_le_bytes(current.attributes.extra.to_le_bytes())))
}

/// # 契約
/// - 前: なし
/// - 拒む: NULL でも DC でもないハンドルなら `Unsupported`
/// - 後: 1 (反時計回り) か 2 (時計回り) なら向きを替えて前の向き。他の値は 0 で変えない。NULL の DC は 0 と ERROR_INVALID_HANDLE。最後のエラーは変えない @test(sake::gditext gditext::the_gditext_scenario_matches_windows)
/// - 変える: env, win.gdi
/// - 失敗: 変えうる env — 最後のエラーを書く途中で止まる
fn set_arc_direction(win: &mut Windows, env: &mut Env<'_>, at: At, [dc, dir]: [u32; 2]) -> Result<Reply, End> {
    const API: &str = "SetArcDirection";
    if dc == 0 {
        return win.fail(env, at.thread, WinError::INVALID_HANDLE, 0);
    }
    // 実機は DC でないハンドルをエラーを変えずに 0 とする (membad プローブの setarcdir.brush)。
    if win.gdi.dc_ref(Hgdi(dc)).is_none() {
        return Ok(Reply::Return(0));
    }
    if dir != 1 && dir != 2 {
        return Ok(Reply::Return(0));
    }
    let current = win.gdi.dc_state_mut(Hgdi(dc)).ok_or(state("DC が無い"))?;
    let previous = current.attributes.arc_direction;
    current.attributes.arc_direction = dir;
    Ok(Reply::Return(previous))
}

/// # 契約
/// - 前: なし
/// - 拒む: NULL でも DC でもないハンドルなら `Unsupported`
/// - 後: 円弧の向き (1 か 2)。NULL の DC は ERROR_INVALID_HANDLE で 0。最後のエラーは変えない @test(sake::gditext gditext::the_gditext_scenario_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — 最後のエラーを書く途中で止まる
fn get_arc_direction(win: &mut Windows, env: &mut Env<'_>, at: At, [dc]: [u32; 1]) -> Result<Reply, End> {
    const API: &str = "GetArcDirection";
    if dc == 0 {
        return win.fail(env, at.thread, WinError::INVALID_HANDLE, 0);
    }
    // 実機は DC でないハンドルをエラーを変えずに 0 とする (membad プローブの getarcdir.brush)。
    let Some(current) = win.gdi.dc_ref(Hgdi(dc)) else {
        return Ok(Reply::Return(0));
    };
    Ok(Reply::Return(current.attributes.arc_direction))
}

/// # 契約
/// - 前: なし
/// - 拒む: NULL でもブラシでもペンでもないハンドルなら `Unsupported`
/// - 後: ブラシ (標準のものも) は TRUE、NULL とペンは FALSE。どれも最後のエラーは変えない @test(sake::dcstate dcstate::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
fn unrealize_object(win: &mut Windows, _: &mut Env<'_>, _: At, [object]: [u32; 1]) -> Result<Reply, End> {
    if object == 0 {
        return Ok(Reply::Return(FALSE));
    }
    match win.gdi.get(Hgdi(object)) {
        Some(Object::Brush(..)) => Ok(Reply::Return(TRUE)),
        Some(Object::Pen(..)) => Ok(Reply::Return(FALSE)),
        Some(Object::Bitmap(..) | Object::Palette(_) | Object::Font(..) | Object::ColorSpace | Object::Dc(_) | Object::Region(_)) | None => Err(unsupported("UnrealizeObject", "ブラシとペンでないハンドル")),
    }
}

/// GDI の SaveDC: DC の状態 (面と選んだオブジェクト・clip・属性、全部) をその DC の積み場に写して積み、深さ (1 始まり) を返す。
///
/// 実機で測った規則 (guest/gditext.golden): 最初は 1、続けて積むと 2。NULL の DC は 0。
///
/// # 契約
/// - 前: なし
/// - 拒む: NULL でも DC でもないハンドルなら `End`
/// - 後: DC なら状態を積んで深さを返す。NULL の DC は 0。最後のエラーは変えない @test(sake::gditext gditext::the_gditext_scenario_matches_windows)
/// - 変える: env, win
/// - 失敗: 変えうる env — 最後のエラーを書く途中で止まる
fn save_dc(win: &mut Windows, env: &mut Env<'_>, at: At, [dc]: [u32; 1]) -> Result<Reply, End> {
    const API: &str = "SaveDC";
    if dc == 0 {
        return Ok(Reply::Return(0));
    }
    // 実機は DC でないハンドルを ERROR_INVALID_HANDLE で 0 とする (membad プローブの savedc.brush)。
    if win.gdi.dc_ref(Hgdi(dc)).is_none() {
        return win.fail(env, at.thread, WinError::INVALID_HANDLE, 0);
    }
    let depth = win.gdi.save_dc(Hgdi(dc)).ok_or(state("DC が無い"))?;
    Ok(Reply::Return(depth))
}

/// GDI の RestoreDC: 積んだ状態に戻す。負の数は今の深さからさかのぼる数、正の数は絶対の深さ。
/// 戻すと、戻した深さとその上は捨てる (だから全部戻すと次の SaveDC はまた 1)。
///
/// 実機で測った規則 (guest/gditext.golden): -1 で一つ戻る。絶対の深さ 1 で最初に戻る。
/// 無い深さ (99) と 0 は FALSE。NULL の DC は FALSE。
///
/// # 契約
/// - 前: なし
/// - 拒む: NULL でも DC でもないハンドルなら `End`
/// - 後: DC で戻す先があれば状態を戻して TRUE。NULL の DC、無い深さ、0 なら FALSE。最後のエラーは変えない @test(sake::gditext gditext::the_gditext_scenario_matches_windows)
/// - 変える: env, win
/// - 失敗: 変えうる env — 最後のエラーを書く途中で止まる
fn restore_dc(win: &mut Windows, env: &mut Env<'_>, at: At, [dc, level]: [u32; 2]) -> Result<Reply, End> {
    const API: &str = "RestoreDC";
    if dc == 0 {
        return Ok(Reply::Return(FALSE));
    }
    // 実機は DC でないハンドルを ERROR_INVALID_HANDLE で FALSE とする (membad プローブの restoredc.brush)。
    if win.gdi.dc_ref(Hgdi(dc)).is_none() {
        return win.fail(env, at.thread, WinError::INVALID_HANDLE, FALSE);
    }
    let level = i32::from_le_bytes(level.to_le_bytes());
    let restored = win.gdi.restore_dc(Hgdi(dc), level).ok_or(state("DC が無い"))?;
    Ok(Reply::Return(if restored { TRUE } else { FALSE }))
}
