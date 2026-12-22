//! DC の属性とブラシ (gdi32 の `SetBkColor`・`SetBkMode`・`SetTextColor`・`SetBrushOrgEx`・`GetBrushOrgEx`・`MoveToEx`・
//! `GetCurrentPositionEx`・`CreateBrushIndirect`・`UnrealizeObject`, guest/dcstate.golden)。
//!
//! 属性は値を確かめずに覚え、前の値を返す。NULL の DC は ERROR_INVALID_HANDLE で失敗の値を返す。

use crate::win::cases::Gdi32Case;
use crate::guest::Va;
use super::api::{dc_ref_of, solid_brush};
use super::{Hgdi, Object};
use crate::end::End;
use crate::win::api::{Api, FALSE, TRUE, api, unsupported};
use crate::win::error::WinError;
use crate::win::{Reply, state};
use crate::win::ctx::Ctx;
use crate::win::gdi32::Gdi;
use crate::win::gdi32::colorref::ColorRef;

/// DC の属性 (guest/dcstate.golden: 作ったときは背景が白で OPAQUE、文字が黒、原点と位置が 0)。値は確かめずに覚える。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Attributes {
    /// 背景の色 (SetBkColor の値そのまま)。
    pub background: ColorRef,
    /// 背景の形 (SetBkMode の値そのまま)。
    pub mode: u32,
    /// 文字の色 (SetTextColor の値そのまま)。
    pub text: ColorRef,
    /// ブラシの原点。
    pub brush_origin: [i32; 2],
    /// ペンの位置。
    pub position: [i32; 2],
    /// 伸縮の形 (SetStretchBltMode の値そのまま。作ったときは BLACKONWHITE = 1)。
    pub stretch: u32,
    /// 多角形の塗りの形 (SetPolyFillMode の値そのまま。作ったときは ALTERNATE = 1)。
    pub polyfill: u32,
    /// ペンの混ぜ方 (SetROP2 の値そのまま。作ったときは R2_COPYPEN = 13)。
    pub rop2: u32,
    /// 破線の位相 (最後に位置を動かしてから線の主軸に進んだ画素数。MoveToEx で 0 に戻る)。
    pub dash: u32,
    /// 文字の揃え (SetTextAlign の値そのまま。作ったときは 0。guest/gditext.golden)。
    pub align: u32,
    /// 文字の間隔 (SetTextCharacterExtra の値そのまま。作ったときは 0。guest/gditext.golden)。
    pub extra: i32,
    /// 円弧の向き (SetArcDirection の 1 か 2。作ったときは反時計回りの 1。guest/gditext.golden)。
    pub arc_direction: u32,
}

/// OPAQUE。
const OPAQUE: u32 = 2;

impl Attributes {
    /// 作ったときの属性。
    pub const INITIAL: Attributes = Attributes { background: ColorRef(0x00FF_FFFF), mode: OPAQUE, text: ColorRef(0), brush_origin: [0, 0], position: [0, 0], stretch: 1, polyfill: 1, rop2: 13, dash: 0, align: 0, extra: 0, arc_direction: 1 };
}

/// DC の属性とブラシの関数。
pub static APIS: [Api; 28] = [
    api!(Gdi32, "SetBkColor", set_bk_color),
    api!(Gdi32, "GetBkColor", get_bk_color),
    api!(Gdi32, "GetTextColor", get_text_color),
    api!(Gdi32, "GetBkMode", get_bk_mode),
    api!(Gdi32, "GetROP2", get_rop2),
    api!(Gdi32, "GetStretchBltMode", get_stretch_blt_mode),
    api!(Gdi32, "GetPolyFillMode", get_poly_fill_mode),
    api!(Gdi32, "SetBkMode", set_bk_mode),
    api!(Gdi32, "SetStretchBltMode", set_stretch_blt_mode),
    api!(Gdi32, "SetPolyFillMode", set_poly_fill_mode),
    api!(Gdi32, "SetROP2", set_rop2),
    api!(Gdi32, "SetTextColor", set_text_color),
    api!(Gdi32, "SetBrushOrgEx", set_brush_org_ex),
    api!(Gdi32, "GetBrushOrgEx", get_brush_org_ex),
    api!(Gdi32, "MoveToEx", move_to_ex),
    api!(Gdi32, "GetCurrentPositionEx", get_current_position_ex),
    api!(Gdi32, "CreateBrushIndirect", create_brush_indirect),
    api!(Gdi32, "UnrealizeObject", unrealize_object),
    api!(Gdi32, "SetTextAlign", set_text_align),
    api!(Gdi32, "GetTextAlign", get_text_align),
    api!(Gdi32, "SetTextCharacterExtra", set_text_character_extra),
    api!(Gdi32, "GetTextCharacterExtra", get_text_character_extra),
    api!(Gdi32, "SetArcDirection", set_arc_direction),
    api!(Gdi32, "SaveDC", save_dc),
    api!(Gdi32, "RestoreDC", restore_dc),
    api!(Gdi32, "GetArcDirection", get_arc_direction),
    api!(Gdi32, "SetMapMode", set_map_mode),
    api!(Gdi32, "GetMapMode", get_map_mode),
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
/// - 後: 属性の中の `which` の欄
/// - 変える: attributes
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(&mut Attributes, Value) -> &mut u32)]
const fn value_of(attributes: &mut Attributes, which: Value) -> &mut u32 {
    match which {
        Value::Background => &mut attributes.background.0,
        Value::Mode => &mut attributes.mode,
        Value::Text => &mut attributes.text.0,
        Value::Stretch => &mut attributes.stretch,
        Value::Polyfill => &mut attributes.polyfill,
        Value::Rop2 => &mut attributes.rop2,
        Value::Align => &mut attributes.align,
    }
}

/// # 契約
/// - 後: 属性の中の `which` の欄
/// - 変える: attributes
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 語はどの値でも (読み書きするか返すだけ)
#[flux_rs::spec(fn(&mut Attributes, Point) -> &mut [i32; 2])]
const fn point_of(attributes: &mut Attributes, which: Point) -> &mut [i32; 2] {
    match which {
        Point::BrushOrigin => &mut attributes.brush_origin,
        Point::Position => &mut attributes.position,
    }
}

/// 値の属性を `value` にして前の値を返す。
///
/// # 契約
/// - 拒む: NULL でも DC でもないハンドルなら `Unsupported`
/// - 後: NULL の DC は ERROR_INVALID_HANDLE で `fail`。他は属性を `value` にして前の値。最後のエラーは変えない @test(sake::guests dcstate::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, [u32; 2], Value, u32) -> Result<Reply, End>)]
fn set_value(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, [dc, value]: [u32; 2], which: Value, fail: u32) -> Result<Reply, End> {
    if dc == 0 {
        return ctx.fail(WinError::INVALID_HANDLE, fail);
    }
    dc_ref_of(ctx.dll(), api, dc)?;
    let current = ctx.dll_mut().dc_state_mut(Hgdi(dc)).ok_or(state("DC が無い"))?;
    let slot = value_of(&mut current.attributes, which);
    let previous = *slot;
    *slot = value;
    Ok(Reply::Return(previous))
}

/// # 契約
/// - 拒む: `set_value` の拒むもの
/// - 後: 背景の色を (確かめずに) 替えて前の色。NULL の DC は ERROR_INVALID_HANDLE で CLR_INVALID @test(sake::guests dcstate::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — `set_value` に従う
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32, u32)) -> Result<Reply, End>)]
fn set_bk_color(ctx: &mut Ctx<'_, '_, Gdi>, (dc, value): (u32, u32)) -> Result<Reply, End> {
    set_value(ctx, "SetBkColor", [dc, value], Value::Background, CLR_INVALID)
}

/// 値の属性を読んで返す。
///
/// # 契約
/// - 拒む: NULL でも DC でもないハンドルなら `Unsupported`
/// - 後: NULL の DC は ERROR_INVALID_HANDLE で `fail`。他は属性の値。最後のエラーは変えない
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, [u32; 1], Value, u32) -> Result<Reply, End>)]
fn get_value(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, [dc]: [u32; 1], which: Value, fail: u32) -> Result<Reply, End> {
    if dc == 0 {
        return ctx.fail(WinError::INVALID_HANDLE, fail);
    }
    let current = dc_ref_of(ctx.dll(), api, dc)?;
    Ok(Reply::Return(*value_of_readonly(&current.attributes, which)))
}

/// # 契約
/// - 後: 属性の `which` の値 (読むだけ)
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(&Attributes, Value) -> &u32)]
const fn value_of_readonly(attributes: &Attributes, which: Value) -> &u32 {
    match which {
        Value::Background => &attributes.background.0,
        Value::Mode => &attributes.mode,
        Value::Text => &attributes.text.0,
        Value::Stretch => &attributes.stretch,
        Value::Polyfill => &attributes.polyfill,
        Value::Rop2 => &attributes.rop2,
        Value::Align => &attributes.align,
    }
}

/// # 契約
/// - 拒む: `get_value` の拒むもの
/// - 後: 背景の色。NULL の DC は ERROR_INVALID_HANDLE で CLR_INVALID
/// - 変える: ctx
/// - 失敗: 変えうる ctx — `get_value` に従う
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32,)) -> Result<Reply, End>)]
fn get_bk_color(ctx: &mut Ctx<'_, '_, Gdi>, (dc,): (u32,)) -> Result<Reply, End> {
    get_value(ctx, "GetBkColor", [dc], Value::Background, CLR_INVALID)
}

/// # 契約
/// - 拒む: `get_value` の拒むもの
/// - 後: 文字の色。NULL の DC は ERROR_INVALID_HANDLE で CLR_INVALID
/// - 変える: ctx
/// - 失敗: 変えうる ctx — `get_value` に従う
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32,)) -> Result<Reply, End>)]
fn get_text_color(ctx: &mut Ctx<'_, '_, Gdi>, (dc,): (u32,)) -> Result<Reply, End> {
    get_value(ctx, "GetTextColor", [dc], Value::Text, CLR_INVALID)
}

/// # 契約
/// - 拒む: `get_value` の拒むもの
/// - 後: 背景の形。NULL の DC は ERROR_INVALID_HANDLE で 0
/// - 変える: ctx
/// - 失敗: 変えうる ctx — `get_value` に従う
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32,)) -> Result<Reply, End>)]
fn get_bk_mode(ctx: &mut Ctx<'_, '_, Gdi>, (dc,): (u32,)) -> Result<Reply, End> {
    get_value(ctx, "GetBkMode", [dc], Value::Mode, 0)
}

/// # 契約
/// - 拒む: `get_value` の拒むもの
/// - 後: ペンの混ぜ方。NULL の DC は ERROR_INVALID_HANDLE で 0
/// - 変える: ctx
/// - 失敗: 変えうる ctx — `get_value` に従う
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32,)) -> Result<Reply, End>)]
fn get_rop2(ctx: &mut Ctx<'_, '_, Gdi>, (dc,): (u32,)) -> Result<Reply, End> {
    get_value(ctx, "GetROP2", [dc], Value::Rop2, 0)
}

/// # 契約
/// - 拒む: `get_value` の拒むもの
/// - 後: 伸縮のモード。NULL の DC は ERROR_INVALID_HANDLE で 0
/// - 変える: ctx
/// - 失敗: 変えうる ctx — `get_value` に従う
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32,)) -> Result<Reply, End>)]
fn get_stretch_blt_mode(ctx: &mut Ctx<'_, '_, Gdi>, (dc,): (u32,)) -> Result<Reply, End> {
    get_value(ctx, "GetStretchBltMode", [dc], Value::Stretch, 0)
}

/// # 契約
/// - 拒む: `get_value` の拒むもの
/// - 後: 多角形の塗りの形。NULL の DC は ERROR_INVALID_HANDLE で 0
/// - 変える: ctx
/// - 失敗: 変えうる ctx — `get_value` に従う
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32,)) -> Result<Reply, End>)]
fn get_poly_fill_mode(ctx: &mut Ctx<'_, '_, Gdi>, (dc,): (u32,)) -> Result<Reply, End> {
    get_value(ctx, "GetPolyFillMode", [dc], Value::Polyfill, 0)
}

/// # 契約
/// - 拒む: `set_value` の拒むもの
/// - 後: 背景の形を (0 や 3 も確かめずに) 替えて前の形。NULL の DC は ERROR_INVALID_HANDLE で 0 @test(sake::guests dcstate::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — `set_value` に従う
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32, u32)) -> Result<Reply, End>)]
fn set_bk_mode(ctx: &mut Ctx<'_, '_, Gdi>, (dc, value): (u32, u32)) -> Result<Reply, End> {
    set_value(ctx, "SetBkMode", [dc, value], Value::Mode, 0)
}

/// # 契約
/// - 拒む: `set_value` の拒むもの
/// - 後: 伸縮の形を (確かめずに) 替えて前の形。NULL の DC は ERROR_INVALID_HANDLE で 0 @test(sake::guests gdistr::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — `set_value` に従う
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32, u32)) -> Result<Reply, End>)]
pub(in crate::win) fn set_stretch_blt_mode(ctx: &mut Ctx<'_, '_, Gdi>, (dc, value): (u32, u32)) -> Result<Reply, End> {
    set_value(ctx, "SetStretchBltMode", [dc, value], Value::Stretch, 0)
}

/// # 契約
/// - 拒む: `set_value` の拒むもの
/// - 後: 多角形の塗りの形を (確かめずに) 替えて前の形。NULL の DC は ERROR_INVALID_HANDLE で 0 @test(sake::guests gdipoly::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — `set_value` に従う
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32, u32)) -> Result<Reply, End>)]
fn set_poly_fill_mode(ctx: &mut Ctx<'_, '_, Gdi>, (dc, value): (u32, u32)) -> Result<Reply, End> {
    set_value(ctx, "SetPolyFillMode", [dc, value], Value::Polyfill, 0)
}

/// # 契約
/// - 拒む: `set_value` の拒むもの
/// - 後: ペンの混ぜ方を (確かめずに) 替えて前の形。NULL の DC は ERROR_INVALID_HANDLE で 0 @test(sake::guests gdiline::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — `set_value` に従う
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32, u32)) -> Result<Reply, End>)]
fn set_rop2(ctx: &mut Ctx<'_, '_, Gdi>, (dc, value): (u32, u32)) -> Result<Reply, End> {
    set_value(ctx, "SetROP2", [dc, value], Value::Rop2, 0)
}

/// # 契約
/// - 拒む: `set_value` の拒むもの
/// - 後: 文字の色を (確かめずに) 替えて前の色。NULL の DC は ERROR_INVALID_HANDLE で CLR_INVALID @test(sake::guests dcstate::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — `set_value` に従う
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32, u32)) -> Result<Reply, End>)]
fn set_text_color(ctx: &mut Ctx<'_, '_, Gdi>, (dc, value): (u32, u32)) -> Result<Reply, End> {
    set_value(ctx, "SetTextColor", [dc, value], Value::Text, CLR_INVALID)
}

/// 点の属性を (`x`, `y`) にし、`old` が NULL でなければ前の点を書く。
///
/// # 契約
/// - 拒む: NULL でも DC でもないハンドルなら `Unsupported`
/// - 後: NULL の DC は ERROR_INVALID_HANDLE で FALSE。他は前の点を `old` へ書いて (書けなければアクセス違反で何も変えない) 点を替えて TRUE。最後のエラーは変えない @test(sake::guests dcstate::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 前の点か最後のエラーを書く途中で止まる
/// - 順序: 前の点を書いてから替える
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, [u32; 4], Point) -> Result<Reply, End>)]
fn set_point(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, [dc, x, y, old]: [u32; 4], which: Point) -> Result<Reply, End> {
    if dc == 0 {
        return ctx.fail(WinError::INVALID_HANDLE, FALSE);
    }
    let mut attributes = dc_ref_of(ctx.dll(), api, dc)?.attributes;
    let previous = *point_of(&mut attributes, which);
    if old != 0
        && let Err(reply) = ctx.write_or_raise(Va::new(old), &point_bytes(previous))?
    {
        return Ok(reply);
    }
    let current = ctx.dll_mut().dc_state_mut(Hgdi(dc)).ok_or(state("DC が無い"))?;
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
/// - 拒む: DC でないハンドル、NULL の出力先なら `Unsupported`
/// - 後: 点を `out` へ書いて TRUE (書けなければアクセス違反)。最後のエラーは変えない @test(sake::guests dcstate::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, [u32; 2], Point) -> Result<Reply, End>)]
fn get_point(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, [dc, out]: [u32; 2], which: Point) -> Result<Reply, End> {
    let mut attributes = dc_ref_of(ctx.dll(), api, dc)?.attributes;
    if out == 0 {
        return Err(unsupported(api, Gdi32Case::NullOut));
    }
    let point = *point_of(&mut attributes, which);
    Ok(ctx.write_or_raise(Va::new(out), &point_bytes(point))?.err().unwrap_or(Reply::Return(TRUE)))
}

/// # 契約
/// - 後: POINT の 8 バイト
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn([i32; 2]) -> [u8; 8])]
const fn point_bytes([x, y]: [i32; 2]) -> [u8; 8] {
    let [x0, x1, x2, x3] = x.to_le_bytes();
    let [y0, y1, y2, y3] = y.to_le_bytes();
    [x0, x1, x2, x3, y0, y1, y2, y3]
}

/// # 契約
/// - 拒む: `set_point` の拒むもの
/// - 後: ブラシの原点を替える (`set_point`) @test(sake::guests dcstate::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — `set_point` に従う
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32, u32, u32, u32)) -> Result<Reply, End>)]
fn set_brush_org_ex(ctx: &mut Ctx<'_, '_, Gdi>, (dc, x, y, old): (u32, u32, u32, u32)) -> Result<Reply, End> {
    set_point(ctx, "SetBrushOrgEx", [dc, x, y, old], Point::BrushOrigin)
}

/// # 契約
/// - 拒む: `get_point` の拒むもの
/// - 後: ブラシの原点を書く (`get_point`) @test(sake::guests dcstate::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — `get_point` に従う
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32, u32)) -> Result<Reply, End>)]
fn get_brush_org_ex(ctx: &mut Ctx<'_, '_, Gdi>, (dc, out): (u32, u32)) -> Result<Reply, End> {
    get_point(ctx, "GetBrushOrgEx", [dc, out], Point::BrushOrigin)
}

/// # 契約
/// - 拒む: `set_point` の拒むもの
/// - 後: ペンの位置を替える (`set_point`) @test(sake::guests dcstate::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — `set_point` に従う
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32, u32, u32, u32)) -> Result<Reply, End>)]
fn move_to_ex(ctx: &mut Ctx<'_, '_, Gdi>, (dc, x, y, old): (u32, u32, u32, u32)) -> Result<Reply, End> {
    set_point(ctx, "MoveToEx", [dc, x, y, old], Point::Position)
}

/// # 契約
/// - 拒む: `get_point` の拒むもの
/// - 後: ペンの位置を書く (`get_point`) @test(sake::guests dcstate::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — `get_point` に従う
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32, u32)) -> Result<Reply, End>)]
fn get_current_position_ex(ctx: &mut Ctx<'_, '_, Gdi>, (dc, out): (u32, u32)) -> Result<Reply, End> {
    get_point(ctx, "GetCurrentPositionEx", [dc, out], Point::Position)
}

/// # 契約
/// - 拒む: BS_SOLID と BS_NULL 以外の形なら `Unsupported`。オブジェクトが尽きれば `Limit(Objects)`
/// - 後: BS_SOLID はその COLORREF (上の 8 ビットも) の単色のブラシ (ハッチは覚えない) を作ってハンドルを返す。BS_NULL は標準の NULL_BRUSH のハンドル。最後のエラーは変えない。LOGBRUSH を読めなければアクセス違反 @test(sake::guests dcstate::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32,)) -> Result<Reply, End>)]
fn create_brush_indirect(ctx: &mut Ctx<'_, '_, Gdi>, (brush,): (u32,)) -> Result<Reply, End> {
    const API: &str = "CreateBrushIndirect";
    let [style, color, _] = match ctx.read_or_raise::<[u32; 3]>(Va::new(brush))? {
        Ok(words) => words,
        Err(reply) => return Ok(reply),
    };
    match style {
        BS_SOLID => solid_brush(ctx, color),
        BS_NULL => Ok(Reply::Return(ctx.dll().stock(NULL_BRUSH).ok_or(state("標準の NULL_BRUSH"))?.0)),
        _ => Err(unsupported(API, Gdi32Case::OtherBrushStyle)),
    }
}

/// # 契約
/// - 拒む: `set_value` の拒むもの
/// - 後: 文字の揃えを (確かめずに) 替えて前の揃え。NULL の DC は ERROR_INVALID_HANDLE で 0xFFFFFFFF @test(sake::guests gditext::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — `set_value` に従う
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32, u32)) -> Result<Reply, End>)]
fn set_text_align(ctx: &mut Ctx<'_, '_, Gdi>, (dc, value): (u32, u32)) -> Result<Reply, End> {
    set_value(ctx, "SetTextAlign", [dc, value], Value::Align, 0xFFFF_FFFF)
}

/// # 契約
/// - 拒む: `get_value` の拒むもの
/// - 後: 文字の揃え。NULL の DC は ERROR_INVALID_HANDLE で 0xFFFFFFFF @test(sake::guests gditext::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — `get_value` に従う
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32,)) -> Result<Reply, End>)]
fn get_text_align(ctx: &mut Ctx<'_, '_, Gdi>, (dc,): (u32,)) -> Result<Reply, End> {
    get_value(ctx, "GetTextAlign", [dc], Value::Align, 0xFFFF_FFFF)
}

/// # 契約
/// - 拒む: `set_value` の拒むもの
/// - 後: 文字の間隔を (負も確かめずに) 替えて前の間隔。NULL の DC は ERROR_INVALID_HANDLE で 0x80000000 @test(sake::guests gditext::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — `set_value` に従う
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32, u32)) -> Result<Reply, End>)]
fn set_text_character_extra(ctx: &mut Ctx<'_, '_, Gdi>, (dc, extra): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "SetTextCharacterExtra";
    if dc == 0 {
        return ctx.fail(WinError::INVALID_HANDLE, 0x8000_0000);
    }
    dc_ref_of(ctx.dll(), API, dc)?;
    let current = ctx.dll_mut().dc_state_mut(Hgdi(dc)).ok_or(state("DC が無い"))?;
    let previous = current.attributes.extra;
    current.attributes.extra = i32::from_le_bytes(extra.to_le_bytes());
    Ok(Reply::Return(u32::from_le_bytes(previous.to_le_bytes())))
}

/// # 契約
/// - 拒む: NULL でも DC でもないハンドルなら `Unsupported`
/// - 後: 文字の間隔。NULL の DC は ERROR_INVALID_HANDLE で 0x80000000。最後のエラーは変えない @test(sake::guests gditext::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32,)) -> Result<Reply, End>)]
fn get_text_character_extra(ctx: &mut Ctx<'_, '_, Gdi>, (dc,): (u32,)) -> Result<Reply, End> {
    const API: &str = "GetTextCharacterExtra";
    if dc == 0 {
        return ctx.fail(WinError::INVALID_HANDLE, 0x8000_0000);
    }
    let current = dc_ref_of(ctx.dll(), API, dc)?;
    Ok(Reply::Return(u32::from_le_bytes(current.attributes.extra.to_le_bytes())))
}

/// # 契約
/// - 拒む: NULL でも DC でもないハンドルなら `Unsupported`
/// - 後: 1 (反時計回り) か 2 (時計回り) なら向きを替えて前の向き。他の値は 0 で変えない。NULL の DC は 0 と ERROR_INVALID_HANDLE。最後のエラーは変えない @test(sake::guests gditext::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32, u32)) -> Result<Reply, End>)]
fn set_arc_direction(ctx: &mut Ctx<'_, '_, Gdi>, (dc, dir): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "SetArcDirection";
    if dc == 0 {
        return ctx.fail(WinError::INVALID_HANDLE, 0);
    }
    dc_ref_of(ctx.dll(), API, dc)?;
    if dir != 1 && dir != 2 {
        return Ok(Reply::Return(0));
    }
    let current = ctx.dll_mut().dc_state_mut(Hgdi(dc)).ok_or(state("DC が無い"))?;
    let previous = current.attributes.arc_direction;
    current.attributes.arc_direction = dir;
    Ok(Reply::Return(previous))
}

/// # 契約
/// - 拒む: NULL でも DC でもないハンドルなら `Unsupported`
/// - 後: 円弧の向き (1 か 2)。NULL の DC は ERROR_INVALID_HANDLE で 0。最後のエラーは変えない @test(sake::guests gditext::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32,)) -> Result<Reply, End>)]
fn get_arc_direction(ctx: &mut Ctx<'_, '_, Gdi>, (dc,): (u32,)) -> Result<Reply, End> {
    const API: &str = "GetArcDirection";
    if dc == 0 {
        return ctx.fail(WinError::INVALID_HANDLE, 0);
    }
    let current = dc_ref_of(ctx.dll(), API, dc)?;
    Ok(Reply::Return(current.attributes.arc_direction))
}

/// # 契約
/// - 拒む: NULL でもブラシでもペンでもないハンドルなら `Unsupported`
/// - 後: ブラシ (標準のものも) は TRUE、NULL とペンは FALSE。どれも最後のエラーは変えない @test(sake::guests dcstate::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32,)) -> Result<Reply, End>)]
fn unrealize_object(ctx: &mut Ctx<'_, '_, Gdi>, (object,): (u32,)) -> Result<Reply, End> {
    if object == 0 {
        return Ok(Reply::Return(FALSE));
    }
    match ctx.dll().get(Hgdi(object)) {
        Some(Object::Brush(_)) => Ok(Reply::Return(TRUE)),
        Some(Object::Pen(..)) => Ok(Reply::Return(FALSE)),
        Some(Object::Bitmap(..) | Object::Palette(_) | Object::Font(..) | Object::ColorSpace | Object::Dc(_) | Object::Region(_)) | None => Err(unsupported("UnrealizeObject", Gdi32Case::NotBrushOrPen)),
    }
}

/// GDI の SaveDC: DC の状態 (面と選んだオブジェクト・clip・属性、全部) をその DC の積み場に写して積み、深さ (1 始まり) を返す。
///
/// 実機で測った規則 (guest/gditext.golden): 最初は 1、続けて積むと 2。NULL の DC は 0。
///
/// # 契約
/// - 拒む: NULL でも DC でもないハンドルなら `End`
/// - 後: DC なら状態を積んで深さを返す。NULL の DC は 0。最後のエラーは変えない @test(sake::guests gditext::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — なし (unsupported は変えない)
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32,)) -> Result<Reply, End>)]
fn save_dc(ctx: &mut Ctx<'_, '_, Gdi>, (dc,): (u32,)) -> Result<Reply, End> {
    const API: &str = "SaveDC";
    if dc == 0 {
        return Ok(Reply::Return(0));
    }
    let depth = ctx.dll_mut().save_dc(Hgdi(dc)).ok_or(unsupported(API, Gdi32Case::NotDc))?;
    Ok(Reply::Return(depth))
}

/// GDI の RestoreDC: 積んだ状態に戻す。負の数は今の深さからさかのぼる数、正の数は絶対の深さ。
/// 戻すと、戻した深さとその上は捨てる (だから全部戻すと次の SaveDC はまた 1)。
///
/// 実機で測った規則 (guest/gditext.golden): -1 で一つ戻る。絶対の深さ 1 で最初に戻る。
/// 無い深さ (99) と 0 は FALSE。NULL の DC は FALSE。
///
/// # 契約
/// - 拒む: NULL でも DC でもないハンドルなら `End`
/// - 後: DC で戻す先があれば状態を戻して TRUE。NULL の DC、無い深さ、0 なら FALSE。最後のエラーは変えない @test(sake::guests gditext::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — なし (unsupported は変えない)
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32, u32)) -> Result<Reply, End>)]
fn restore_dc(ctx: &mut Ctx<'_, '_, Gdi>, (dc, level): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "RestoreDC";
    if dc == 0 {
        return Ok(Reply::Return(FALSE));
    }
    let level = i32::from_le_bytes(level.to_le_bytes());
    let restored = ctx.dll_mut().restore_dc(Hgdi(dc), level).ok_or(unsupported(API, Gdi32Case::NotDc))?;
    Ok(Reply::Return(if restored { TRUE } else { FALSE }))
}

/// MM_TEXT: 論理の単位が画素の写像の形。DC の写像の形はいつもこれ (他の形は [`map_mode_step`] が拒む)。
pub const MM_TEXT: u32 = 1;
/// 写像の形の最大 (MM_ANISOTROPIC)。
const MM_MAX: u32 = 8;

/// SetMapMode に渡された形の扱い (Windows 実機 guest/mapmode.golden)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MapStep {
    /// MM_TEXT: 形を MM_TEXT にして前の形 (MM_TEXT) を返す。
    Text,
    /// 範囲の外 (0 と 9 以上): 0 を返し、形も最後のエラーも変えない。
    OutOfRange,
}

/// SetMapMode の形を分ける。
///
/// # 契約
/// - 拒む: 2 から 8 (測っていない形) は `Err(MapModeUnmeasured)` @kani(gdi_map_mode_step)
/// - 後: 1 は `Text`、0 と 9 以上は `OutOfRange` @kani(gdi_map_mode_step)
///
/// 篩型で絞らない: 形はどの値でも (範囲で分けるだけ)
#[flux_rs::spec(fn(u32) -> Result<MapStep, Gdi32Case>)]
pub const fn map_mode_step(mode: u32) -> Result<MapStep, Gdi32Case> {
    if mode == MM_TEXT {
        Ok(MapStep::Text)
    } else if mode == 0 || mode > MM_MAX {
        Ok(MapStep::OutOfRange)
    } else {
        Err(Gdi32Case::MapModeUnmeasured)
    }
}

/// # 契約
/// - 拒む: NULL でも DC でもないハンドル、[`map_mode_step`] の拒む形なら `Unsupported`
/// - 後: NULL の DC は ERROR_INVALID_PARAMETER で 0。MM_TEXT は前の形 MM_TEXT を返す。範囲の外の形は 0。どれも DC の形は MM_TEXT のままで、NULL の DC の他は最後のエラーを変えない (Windows 実機 guest/mapmode.golden) @test(sake::guests mapmode::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32, u32)) -> Result<Reply, End>)]
fn set_map_mode(ctx: &mut Ctx<'_, '_, Gdi>, (dc, mode): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "SetMapMode";
    if dc == 0 {
        return ctx.fail(WinError::INVALID_PARAMETER, 0);
    }
    dc_ref_of(ctx.dll(), API, dc)?;
    match map_mode_step(mode).map_err(|case| unsupported(API, case))? {
        MapStep::Text => Ok(Reply::Return(MM_TEXT)),
        MapStep::OutOfRange => Ok(Reply::Return(0)),
    }
}

/// # 契約
/// - 拒む: NULL でも DC でもないハンドルなら `Unsupported`
/// - 後: NULL の DC は ERROR_INVALID_PARAMETER で 0。他は DC の形 MM_TEXT で最後のエラーは変えない (Windows 実機 guest/mapmode.golden) @test(sake::guests mapmode::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32,)) -> Result<Reply, End>)]
fn get_map_mode(ctx: &mut Ctx<'_, '_, Gdi>, (dc,): (u32,)) -> Result<Reply, End> {
    const API: &str = "GetMapMode";
    if dc == 0 {
        return ctx.fail(WinError::INVALID_PARAMETER, 0);
    }
    dc_ref_of(ctx.dll(), API, dc)?;
    Ok(Reply::Return(MM_TEXT))
}
