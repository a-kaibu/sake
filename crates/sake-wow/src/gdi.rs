//! GDI の関数。

use sake::end::End;
use sake::guest::Va;
use sake::win::api::Dll::Gdi32;
use sake::win::api::unsupported;
use sake::win::cases::Win16Case;
use sake::win::ctx::Ctx;
use sake::win::state;
use sake::win::win16::Win16;
use sake_win16_core::records::{self, METRICS, OBJECT, int};
use sake_win16_core::stack::Arg;
use sake_win16_core::system::AfterFlat;

use crate::gate::{Api16, Call, Call16, Flat, Handler16, Reply16, Returned};
use crate::guest;
use crate::thunk::{Outcome, Param};

/// 引数の幅だけを変えて gdi32 の `to` を呼ぶ行。
const fn thunk(name: &'static str, params: &'static [Param], to: &'static str, answer: Outcome) -> Api16 {
    Api16 { module: "GDI", name, params, call: Call::Thunk { dll: Gdi32, name: to, answer } }
}

use Param::{Byte, Far, Handle, In, Int, Long, Word};
use sake_win16::layout::LOGFONT;

/// 関数の表。
pub(crate) static GDI: &[Api16] = &[
    thunk("PATBLT", &[Handle, Int, Int, Int, Int, Long], "PatBlt", Outcome::Plain),
    thunk("TEXTOUT", &[Handle, Int, Int, Far, Int], "TextOutA", Outcome::Plain),
    thunk("BITBLT", &[Handle, Int, Int, Int, Int, Handle, Int, Int, Long], "BitBlt", Outcome::Plain),
    thunk("SELECTOBJECT", &[Handle, Handle], "SelectObject", Outcome::Handle),
    thunk("CREATEBITMAP", &[Int, Int, Byte, Byte, Far], "CreateBitmap", Outcome::Handle),
    thunk("CREATECOMPATIBLEBITMAP", &[Handle, Int, Int], "CreateCompatibleBitmap", Outcome::Handle),
    thunk("CREATECOMPATIBLEDC", &[Handle], "CreateCompatibleDC", Outcome::Handle),
    thunk("DELETEDC", &[Handle], "DeleteDC", Outcome::Frees(0)),
    thunk("DELETEOBJECT", &[Handle], "DeleteObject", Outcome::Frees(0)),
    thunk("GETDEVICECAPS", &[Handle, Int], "GetDeviceCaps", Outcome::Plain),
    thunk("GETSTOCKOBJECT", &[Word], "GetStockObject", Outcome::Handle),
    thunk("CREATEIC", &[Far, Far, Far, Far], "CreateICA", Outcome::Handle),
    thunk("SETMAPMODE", &[Handle, Int], "SetMapMode", Outcome::Plain),
    thunk("LINETO", &[Handle, Int, Int], "LineTo", Outcome::Plain),
    thunk("SETPIXEL", &[Handle, Int, Int, Long], "SetPixel", Outcome::Plain),
    thunk("PLAYMETAFILE", &[Handle, Handle], "PlayMetaFile", Outcome::Plain),
    thunk("DELETEMETAFILE", &[Handle], "DeleteMetaFile", Outcome::Frees(0)),
    Api16 { module: "GDI", name: "SETMETAFILEBITS", params: &[Word], call: Call::Own(Handler16(set_meta_file_bits)) },
    thunk("INTERSECTCLIPRECT", &[Handle, Int, Int, Int, Int], "IntersectClipRect", Outcome::Plain),
    thunk("CREATEPEN", &[Int, Int, Long], "CreatePen", Outcome::Handle),
    thunk("CREATESOLIDBRUSH", &[Long], "CreateSolidBrush", Outcome::Handle),
    thunk("CREATEPALETTE", &[Far], "CreatePalette", Outcome::Handle),
    thunk("SETBKCOLOR", &[Handle, Long], "SetBkColor", Outcome::Plain),
    thunk("SETBKMODE", &[Handle, Int], "SetBkMode", Outcome::Plain),
    thunk("SETROP2", &[Handle, Int], "SetROP2", Outcome::Plain),
    thunk("SETSTRETCHBLTMODE", &[Handle, Int], "SetStretchBltMode", Outcome::Plain),
    thunk("SETTEXTCOLOR", &[Handle, Long], "SetTextColor", Outcome::Plain),
    thunk("ARC", &[Handle, Int, Int, Int, Int, Int, Int, Int, Int], "Arc", Outcome::Plain),
    thunk("RECTANGLE", &[Handle, Int, Int, Int, Int], "Rectangle", Outcome::Plain),
    thunk("STRETCHBLT", &[Handle, Int, Int, Int, Int, Handle, Int, Int, Int, Int, Long], "StretchBlt", Outcome::Plain),
    thunk("SELECTCLIPRGN", &[Handle, Handle], "SelectClipRgn", Outcome::Plain),
    thunk("CREATEELLIPTICRGN", &[Int, Int, Int, Int], "CreateEllipticRgn", Outcome::Handle),
    thunk("CREATEPATTERNBRUSH", &[Handle], "CreatePatternBrush", Outcome::Handle),
    thunk("CREATEFONTINDIRECT", &[In(LOGFONT)], "CreateFontIndirectA", Outcome::Handle),
    thunk("GETPIXEL", &[Handle, Int, Int], "GetPixel", Outcome::Plain),
    thunk("UNREALIZEOBJECT", &[Handle], "UnrealizeObject", Outcome::Plain),
    thunk("ANIMATEPALETTE", &[Handle, Word, Word, Far], "AnimatePalette", Outcome::Plain),
    thunk("GETBITMAPBITS", &[Handle, Long, Far], "GetBitmapBits", Outcome::Plain),
    Api16 { module: "GDI", name: "SETWINDOWORG", params: &[Handle, Int, Int], call: Call::Own(Handler16(|ctx, call| previous(ctx, call, "SetWindowOrgEx"))) },
    Api16 { module: "GDI", name: "MOVETO", params: &[Handle, Int, Int], call: Call::Own(Handler16(|ctx, call| previous(ctx, call, "MoveToEx"))) },
    Api16 { module: "GDI", name: "SETWINDOWEXT", params: &[Handle, Int, Int], call: Call::Own(Handler16(|ctx, call| previous(ctx, call, "SetWindowExtEx"))) },
    Api16 { module: "GDI", name: "SETVIEWPORTEXT", params: &[Handle, Int, Int], call: Call::Own(Handler16(|ctx, call| previous(ctx, call, "SetViewportExtEx"))) },
    Api16 { module: "GDI", name: "SETVIEWPORTORG", params: &[Handle, Int, Int], call: Call::Own(Handler16(|ctx, call| previous(ctx, call, "SetViewportOrgEx"))) },
    Api16 { module: "GDI", name: "SETBRUSHORG", params: &[Handle, Int, Int], call: Call::Own(Handler16(|ctx, call| previous(ctx, call, "SetBrushOrgEx"))) },
    Api16 { module: "GDI", name: "POLYLINE", params: &[Handle, Long, Int], call: Call::Own(Handler16(polyline)) },
    Api16 { module: "GDI", name: "MULDIV", params: &[Int, Int, Int], call: Call::Own(Handler16(mul_div)) },
    Api16 { module: "GDI", name: "GETOBJECT", params: &[Handle, Int, Long], call: Call::Own(Handler16(get_object)) },
    Api16 { module: "GDI", name: "GETTEXTEXTENT", params: &[Handle, Long, Int], call: Call::Own(Handler16(get_text_extent)) },
    Api16 { module: "GDI", name: "GETTEXTMETRICS", params: &[Handle, Long], call: Call::Own(Handler16(get_text_metrics)) },
];

/// 前の値 (SIZE か POINT) を DX:AX に詰めて返す `to` (`…Ex` の関数) を呼ぶ。
///
/// # 契約
/// - 拒む: 引数の数が違えば `End`
/// - 後: 下位が前の横、上位が前の縦 ([`extent_back`]) @test(sake::win16gui lines_and_coordinates_are_those_of_gdi)
#[flux_rs::spec(fn(&mut Ctx<Win16>, &Call16, &str) -> Result<Reply16, End>)]
fn previous(ctx: &mut Ctx<'_, '_, Win16>, call: &Call16, to: &'static str) -> Result<Reply16, End> {
    let [dc, x, y] = call.args[..] else { return Err(state("引数の数")) };
    let args = vec![Arg::Value(guest::wide(ctx, dc)?), Arg::Value(int(x)), Arg::Value(int(y)), Arg::Bytes(vec![0; 8])];
    Ok(Reply16::Flat(Flat { dll: Gdi32, name: to, args, back: AfterFlat::Extent, keep: Vec::new() }))
}

/// 大域の塊のバイト列を `SetMetaFileBitsEx` に渡す。16 ビットでは塊がそのままメタファイルになり、GDI が持つので、錠をかけたままにする。
///
/// # 契約
/// - 拒む: 引数の数が違うか、kome の失敗なら `End`
/// - 後: 作ったメタファイルのハンドル。塊でなければ 0 @test(sake::win16meta a_metafile_in_a_global_block_plays_onto_a_bitmap)
#[flux_rs::spec(fn(&mut Ctx<Win16>, &Call16) -> Result<Reply16, End>)]
fn set_meta_file_bits(ctx: &mut Ctx<'_, '_, Win16>, call: &Call16) -> Result<Reply16, End> {
    let handle = call.only()?;
    let global = &mut ctx.dll_mut().running()?.global;
    let (Some(piece), Some(far)) = (global.get(handle), global.lock(handle)) else { return Ok(Reply16::Return(0)) };
    let args = vec![Arg::Value(piece.size), Arg::Value(guest::far(ctx, far)?)];
    Ok(Reply16::Flat(Flat { dll: Gdi32, name: "SetMetaFileBitsEx", args, back: AfterFlat::Handle, keep: Vec::new() }))
}

/// 16 ビットの POINT の並びを広げて Polyline を呼ぶ。
///
/// # 契約
/// - 拒む: 引数の数が違うか、点の数が負か、点の並びを読めなければ `End`
/// - 後: 広げた点で Polyline の答え @test(sake::win16gui lines_and_coordinates_are_those_of_gdi)
#[flux_rs::spec(fn(&mut Ctx<Win16>, &Call16) -> Result<Reply16, End>)]
fn polyline(ctx: &mut Ctx<'_, '_, Win16>, call: &Call16) -> Result<Reply16, End> {
    let [dc, far, count] = call.args[..] else { return Err(state("引数の数")) };
    let count = int(count);
    let len = records::points_len(count).ok_or(unsupported("Polyline", Win16Case::NegativeCount))?;
    let at = Va::new(guest::far(ctx, far)?);
    let thin = guest::bytes(ctx, at, len)?;
    let args = vec![Arg::Value(guest::wide(ctx, dc)?), Arg::Bytes(records::points(&thin)), Arg::Value(count)];
    Ok(Reply16::Flat(Flat { dll: Gdi32, name: "Polyline", args, back: AfterFlat::Plain, keep: Vec::new() }))
}

/// 16 ビットの MulDiv ([`sake_win16::math::mul_div`])。
///
/// # 契約
/// - 拒む: 引数の数が違えば `End`
/// - 後: [`sake_win16::math::mul_div`] の値 @test(sake::win16gui lines_and_coordinates_are_those_of_gdi)
#[flux_rs::spec(fn(&mut Ctx<Win16>, &Call16) -> Result<Reply16, End>)]
fn mul_div(_: &mut Ctx<'_, '_, Win16>, call: &Call16) -> Result<Reply16, End> {
    let [number, numerator, denominator] = call.args[..] else { return Err(state("引数の数")) };
    let [number, numerator, denominator] = [number, numerator, denominator].map(|value| {
        let [low, high, _, _] = value.to_le_bytes();
        i16::from_le_bytes([low, high])
    });
    let found = sake_win16::math::mul_div(number, sake_win16::math::Ratio { numerator, denominator });
    Ok(Reply16::Return(u32::from(found.cast_unsigned())))
}

/// 書いた写しを読む。
///
/// # 契約
/// - 拒む: 写しが無いか読めなければ `End`
/// - 後: 写しの頭の `len` バイト @test(sake::win16gui drawing_objects_are_described)
#[flux_rs::spec(fn(&mut Ctx<Win16>, &Returned) -> Result<[u8; N], End>)]
fn scratch<const N: usize>(ctx: &mut Ctx<'_, '_, Win16>, returned: &Returned) -> Result<[u8; N], End> {
    let at = returned.scratch.first().ok_or(state("写しの番地"))?;
    guest::array(ctx, *at)
}

/// GetObjectA の答えを 16 ビットの BITMAP・LOGBRUSH・LOGPEN・LOGFONT にし、求められた長さまで書いて、書いた長さを返す。
///
/// # 契約
/// - 拒む: 引数の数が違うか、読み書きできない番地か、kome の失敗なら `End`
/// - 後: GetObjectA の答えを 16 ビットの BITMAP・LOGBRUSH・LOGPEN・LOGFONT にし、求められた長さまで書いて、書いた長さを返す @test(sake::win16gui drawing_objects_are_described)
#[flux_rs::spec(fn(&mut Ctx<Win16>, &Call16) -> Result<Reply16, End>)]
fn get_object(ctx: &mut Ctx<'_, '_, Win16>, call: &Call16) -> Result<Reply16, End> {
    let [object, size, far] = call.args[..] else { return Err(state("引数の数")) };
    let args = vec![Arg::Value(guest::wide(ctx, object)?), Arg::Value(60), Arg::Bytes(vec![0; OBJECT])];
    Ok(Reply16::Flat(Flat { dll: Gdi32, name: "GetObjectA", args, back: AfterFlat::Object, keep: vec![size, far] }))
}

/// GetObjectA の答えを 16 ビットの形で書き、書いた長さを返す。
///
/// # 契約
/// - 拒む: 写しを読めないか、書けなければ `End`
/// - 後: GetObjectA の答えを 16 ビットの形で書き、書いた長さを返す @test(sake::win16gui drawing_objects_are_described)
#[flux_rs::spec(fn(&mut Ctx<Win16>, &Returned) -> Result<u32, End>)]
pub(crate) fn object_back(ctx: &mut Ctx<'_, '_, Win16>, returned: &Returned) -> Result<u32, End> {
    let [size, to] = returned.keep[..] else { return Err(state("GetObject")) };
    if returned.value == 0 {
        return Ok(0);
    }
    let wide: [u8; OBJECT] = scratch(ctx, returned)?;
    let mut thin = records::object(returned.value, &wide).ok_or(unsupported("GetObject", Win16Case::ObjectKind))?;
    thin.truncate(usize::try_from(size).map_err(|_| state("GetObject の答えの長さ"))?);
    let to = Va::new(guest::far(ctx, to)?);
    guest::put(ctx, to, &thin)?;
    u32::try_from(thin.len()).map_err(|_| state("GetObject の答えの長さ"))
}

/// 下位が幅、上位が高さ。失敗なら 0。
///
/// # 契約
/// - 拒む: 引数の数が違うか、読み書きできない番地か、kome の失敗なら `End`
/// - 後: 下位が幅、上位が高さ。失敗なら 0 @test(sake::win16gui drawing_objects_are_described)
#[flux_rs::spec(fn(&mut Ctx<Win16>, &Call16) -> Result<Reply16, End>)]
fn get_text_extent(ctx: &mut Ctx<'_, '_, Win16>, call: &Call16) -> Result<Reply16, End> {
    let [dc, text, len] = call.args[..] else { return Err(state("引数の数")) };
    let args = vec![Arg::Value(guest::wide(ctx, dc)?), Arg::Value(guest::far(ctx, text)?), Arg::Value(int(len)), Arg::Bytes(vec![0; 8])];
    Ok(Reply16::Flat(Flat { dll: Gdi32, name: "GetTextExtentPoint32A", args, back: AfterFlat::Extent, keep: Vec::new() }))
}

/// 下位が幅、上位が高さ。失敗なら 0。
///
/// # 契約
/// - 拒む: 写しを読めないか、書けなければ `End`
/// - 後: 下位が幅、上位が高さ。失敗なら 0 @test(sake::win16gui drawing_objects_are_described)
#[flux_rs::spec(fn(&mut Ctx<Win16>, &Returned) -> Result<u32, End>)]
pub(crate) fn extent_back(ctx: &mut Ctx<'_, '_, Win16>, returned: &Returned) -> Result<u32, End> {
    let size: [u8; 8] = scratch(ctx, returned)?;
    Ok(if returned.value == 0 { 0 } else { records::extent(&size) })
}

/// 16 ビットの TEXTMETRIC を書いて 1。失敗なら 0。
///
/// # 契約
/// - 拒む: 引数の数が違うか、読み書きできない番地か、kome の失敗なら `End`
/// - 後: 16 ビットの TEXTMETRIC を書いて 1。失敗なら 0 @test(sake::win16gui drawing_objects_are_described)
#[flux_rs::spec(fn(&mut Ctx<Win16>, &Call16) -> Result<Reply16, End>)]
fn get_text_metrics(ctx: &mut Ctx<'_, '_, Win16>, call: &Call16) -> Result<Reply16, End> {
    let [dc, far] = call.args[..] else { return Err(state("引数の数")) };
    let args = vec![Arg::Value(guest::wide(ctx, dc)?), Arg::Bytes(vec![0; METRICS])];
    Ok(Reply16::Flat(Flat { dll: Gdi32, name: "GetTextMetricsA", args, back: AfterFlat::Metrics, keep: vec![far] }))
}

/// 16 ビットの TEXTMETRIC を書いて 1。失敗なら 0。
///
/// # 契約
/// - 拒む: 写しを読めないか、書けなければ `End`
/// - 後: 16 ビットの TEXTMETRIC を書いて 1。失敗なら 0 @test(sake::win16gui drawing_objects_are_described)
#[flux_rs::spec(fn(&mut Ctx<Win16>, &Returned) -> Result<u32, End>)]
pub(crate) fn metrics_back(ctx: &mut Ctx<'_, '_, Win16>, returned: &Returned) -> Result<u32, End> {
    let [to] = returned.keep[..] else { return Err(state("TEXTMETRIC")) };
    if returned.value == 0 {
        return Ok(0);
    }
    let wide: [u8; METRICS] = scratch(ctx, returned)?;
    let to = Va::new(guest::far(ctx, to)?);
    guest::put(ctx, to, &records::metrics(&wide))?;
    Ok(1)
}
