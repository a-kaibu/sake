//! GDI の関数。

use super::cases::Win16Case;
use super::gate::{Api16, Arg, AfterFlat, Call, Call16, Flat, Handler16, Reply16, Returned};
use super::thunk::{Outcome, Param};
use super::outside;
use crate::end::End;
use crate::guest::Va;
use crate::win::api::Dll::Gdi32;
use crate::win::api::unsupported;
use crate::win::env::abi::{self, Guest};
use crate::win::{Env, Windows, state};

/// 引数の幅だけを変えて gdi32 の `to` を呼ぶ行。
const fn thunk(name: &'static str, params: &'static [Param], to: &'static str, answer: Outcome) -> Api16 {
    Api16 { module: "GDI", name, params, call: Call::Thunk { dll: Gdi32, name: to, answer } }
}

use Param::{Byte, Far, Handle, In, Int, Long, Word};
use sake_win16::layout::LOGFONT;

/// 関数の表。
pub(super) static GDI: &[Api16] = &[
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
    Api16 { module: "GDI", name: "SETWINDOWORG", params: &[Handle, Int, Int], call: Call::Own(Handler16(|win, _, call| previous(win, call, "SetWindowOrgEx"))) },
    Api16 { module: "GDI", name: "MOVETO", params: &[Handle, Int, Int], call: Call::Own(Handler16(|win, _, call| previous(win, call, "MoveToEx"))) },
    Api16 { module: "GDI", name: "SETWINDOWEXT", params: &[Handle, Int, Int], call: Call::Own(Handler16(|win, _, call| previous(win, call, "SetWindowExtEx"))) },
    Api16 { module: "GDI", name: "SETVIEWPORTEXT", params: &[Handle, Int, Int], call: Call::Own(Handler16(|win, _, call| previous(win, call, "SetViewportExtEx"))) },
    Api16 { module: "GDI", name: "SETVIEWPORTORG", params: &[Handle, Int, Int], call: Call::Own(Handler16(|win, _, call| previous(win, call, "SetViewportOrgEx"))) },
    Api16 { module: "GDI", name: "SETBRUSHORG", params: &[Handle, Int, Int], call: Call::Own(Handler16(|win, _, call| previous(win, call, "SetBrushOrgEx"))) },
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
/// - 変える: なし
///
/// 篩型で絞らない: 引数はプログラムが積んだまま (合わなければ拒むか、写すだけ)
#[flux_rs::spec(fn(&Windows, &Call16, &str) -> Result<Reply16, End>)]
fn previous(win: &Windows, call: &Call16, to: &'static str) -> Result<Reply16, End> {
    let [dc, x, y] = call.args[..] else { return Err(state("引数の数")) };
    let args = vec![Arg::Value(win.wide_handle(dc)), Arg::Value(super::thunk::signed(x)), Arg::Value(super::thunk::signed(y)), Arg::Bytes(vec![0; 8])];
    Ok(Reply16::Flat(Flat { dll: Gdi32, name: to, args, back: AfterFlat::Extent, keep: Vec::new() }))
}

/// 16 ビットの POINT の並びを広げて Polyline を呼ぶ。
///
/// # 契約
/// - 拒む: 引数の数が違うか、点の数が負か、点の並びを読めなければ `End`
/// - 後: 広げた点で Polyline の答え @test(sake::win16gui lines_and_coordinates_are_those_of_gdi)
/// - 変える: env
/// - 失敗: 変えうる env — 読む途中で止まる
///
/// 篩型で絞らない: 引数はプログラムが積んだまま (負の数は断る)
#[flux_rs::spec(fn(&mut Windows, &mut Env, &Call16) -> Result<Reply16, End>)]
fn polyline(win: &mut Windows, env: &mut Env<'_>, call: &Call16) -> Result<Reply16, End> {
    let [dc, far, count] = call.args[..] else { return Err(state("引数の数")) };
    let count = super::thunk::signed(count);
    let points = usize::try_from(count.cast_signed()).map_err(|_| unsupported("Polyline", Win16Case::NegativeCount))?;
    let bytes = super::layout::bytes16(win, env, Va::new(win.far(far)?), points.saturating_mul(4))?;
    let wide: Vec<u8> = bytes.as_chunks::<2>().0.iter().flat_map(|pair| sake_win16::layout::signed(u16::from_le_bytes(*pair)).to_le_bytes()).collect();
    let args = vec![Arg::Value(win.wide_handle(dc)), Arg::Bytes(wide), Arg::Value(count)];
    Ok(Reply16::Flat(Flat { dll: Gdi32, name: "Polyline", args, back: AfterFlat::Plain, keep: Vec::new() }))
}

/// 16 ビットの MulDiv ([`sake_win16::math::mul_div`])。
///
/// # 契約
/// - 拒む: 引数の数が違えば `End`
/// - 後: [`sake_win16::math::mul_div`] の値 @test(sake::win16gui lines_and_coordinates_are_those_of_gdi)
/// - 変える: なし
///
/// 篩型で絞らない: 引数はプログラムが積んだまま (どの値でも答えがある)
#[flux_rs::spec(fn(&mut Windows, &mut Env, &Call16) -> Result<Reply16, End>)]
fn mul_div(_: &mut Windows, _: &mut Env<'_>, call: &Call16) -> Result<Reply16, End> {
    let [number, numerator, denominator] = call.args[..] else { return Err(state("引数の数")) };
    let [number, numerator, denominator] = [number, numerator, denominator].map(|value| {
        let [low, high, _, _] = value.to_le_bytes();
        i16::from_le_bytes([low, high])
    });
    let found = sake_win16::math::mul_div(number, sake_win16::math::Ratio { numerator, denominator });
    Ok(Reply16::Return(u32::from(found.cast_unsigned())))
}

/// 4 バイトごとの値 (余りは落とす)。
///
/// # 契約
/// - 後: 4 バイトごとの値 (余りは落とす) @test(sake::win16gui drawing_objects_are_described)
///
/// 篩型で絞らない: 値はどれでも (合わなければ拒むか、写すだけ)
fn words(bytes: &[u8]) -> Vec<u32> {
    bytes.as_chunks::<4>().0.iter().copied().map(u32::from_le_bytes).collect()
}

/// 書いた写しを読む。
///
/// # 契約
/// - 拒む: 写しが無いか読めなければ `End`
/// - 後: 写しの頭の `len` バイト @test(sake::win16gui drawing_objects_are_described)
/// - 変える: env
/// - 失敗: 変えうる env — 読む途中で止まる
///
/// 篩型で絞らない: 値はどれでも (合わなければ拒むか、写すだけ)
#[flux_rs::spec(fn(&Windows, &mut Env, &Returned, usize) -> Result<Vec<u8>, End>)]
fn scratch(win: &Windows, env: &mut Env<'_>, returned: &Returned, len: usize) -> Result<Vec<u8>, End> {
    let at = returned.scratch.first().ok_or(state("写しの番地"))?;
    let bytes = abi::read_vec(win.core.process, env, *at, len).or_fault()?.map_err(|_| state("写しを読めない"))?;
    Ok(bytes)
}

/// 下位 2 バイト。
///
/// # 契約
/// - 後: 下位 2 バイト @test(sake::win16gui drawing_objects_are_described)
///
/// 篩型で絞らない: 値はどれでも (合わなければ拒むか、写すだけ)
const fn low(value: u32) -> [u8; 2] { let [a, b, _, _] = value.to_le_bytes(); [a, b] }

/// `far` から `bytes` が並ぶ。
///
/// # 契約
/// - 拒む: far ポインターが指す所が無いか書けなければ `End`
/// - 後: `far` から `bytes` が並ぶ @test(sake::win16gui drawing_objects_are_described)
/// - 変える: env
/// - 失敗: 変えうる env — 書く途中で止まる
///
/// 篩型で絞らない: 値はどれでも (合わなければ拒むか、写すだけ)
#[flux_rs::spec(fn(&Windows, &mut Env, u32, &[u8]) -> Result<(), End>)]
fn put(win: &Windows, env: &mut Env<'_>, far: u32, bytes: &[u8]) -> Result<(), End> {
    let at = crate::guest::Va::new(win.far(far)?);
    abi::write_bytes(win.core.process, env, at, bytes).or_fault()?.map_err(|_| outside())
}

/// GetObjectA の答えを 16 ビットの BITMAP・LOGBRUSH・LOGPEN・LOGFONT にし、求められた長さまで書いて、書いた長さを返す。
///
/// # 契約
/// - 拒む: 引数の数が違うか、読み書きできない番地か、kome の失敗なら `End`
/// - 後: GetObjectA の答えを 16 ビットの BITMAP・LOGBRUSH・LOGPEN・LOGFONT にし、求められた長さまで書いて、書いた長さを返す @test(sake::win16gui drawing_objects_are_described)
/// - 変える: なし
///
/// 篩型で絞らない: 引数はプログラムが積んだまま (合わなければ拒むか、写すだけ)
#[flux_rs::spec(fn(&mut Windows, &mut Env, &Call16) -> Result<Reply16, End>)]
fn get_object(win: &mut Windows, _env: &mut Env<'_>, call: &Call16) -> Result<Reply16, End> {
    let [object, size, far] = call.args[..] else { return Err(state("引数の数")) };
    let args = vec![Arg::Value(win.wide_handle(object)), Arg::Value(60), Arg::Bytes(vec![0; 60])];
    Ok(Reply16::Flat(Flat { dll: Gdi32, name: "GetObjectA", args, back: AfterFlat::Object, keep: vec![size, far] }))
}

/// GetObjectA の答えを 16 ビットの形で書き、書いた長さを返す。
///
/// # 契約
/// - 拒む: 写しを読めないか、書けなければ `End`
/// - 後: GetObjectA の答えを 16 ビットの形で書き、書いた長さを返す @test(sake::win16gui drawing_objects_are_described)
/// - 変える: env
/// - 失敗: 変えうる env — 写す途中で止まる
///
/// 篩型で絞らない: 値はどれでも (合わなければ拒むか、写すだけ)
#[flux_rs::spec(fn(&Windows, &mut Env, &Returned) -> Result<u32, End>)]
pub(super) fn object_back(win: &Windows, env: &mut Env<'_>, returned: &Returned) -> Result<u32, End> {
    let [size, far] = returned.keep[..] else { return Err(state("GetObject")) };
    let bytes = scratch(win, env, returned, 60)?;
    let wide = words(&bytes);
    let mut narrow: Vec<u8> = match (returned.value, &wide[..]) {
        // BITMAP: 種類、幅、高さ、一行のバイト数、面の数、画素のビット数、番地。
        (24, [kind, width, height, stride, depth, ..]) => {
            let [planes, _, bits, _] = depth.to_le_bytes();
            [low(*kind), low(*width), low(*height), low(*stride), [planes, bits], [0, 0], [0, 0]].concat()
        }
        // LOGBRUSH: 形、色、網。
        (12, [style, color, hatch, ..]) => [&low(*style)[..], &color.to_le_bytes(), &low(*hatch)].concat(),
        // LOGPEN: 形、太さ、色。
        (16, [style, x, y, color, ..]) => [&low(*style)[..], &low(*x), &low(*y), &color.to_le_bytes()].concat(),
        // LOGFONT: 五つの数、八つのバイト、書体の名前。
        (60, [height, width, escapement, orientation, weight, ..]) => {
            let mut font = [low(*height), low(*width), low(*escapement), low(*orientation), low(*weight)].concat();
            font.extend_from_slice(bytes.get(20..60).ok_or(state("LOGFONT"))?);
            font
        }
        (0, _) => return Ok(0),
        _ => return Err(unsupported("GetObject", Win16Case::ObjectKind)),
    };
    let length = u32::try_from(narrow.len()).map_err(|_| state("GetObject の答えの長さ"))?.min(size);
    narrow.truncate(usize::try_from(length).map_err(|_| state("GetObject の答えの長さ"))?);
    put(win, env, far, &narrow)?;
    Ok(length)
}

/// 下位が幅、上位が高さ。失敗なら 0。
///
/// # 契約
/// - 拒む: 引数の数が違うか、読み書きできない番地か、kome の失敗なら `End`
/// - 後: 下位が幅、上位が高さ。失敗なら 0 @test(sake::win16gui drawing_objects_are_described)
/// - 変える: なし
///
/// 篩型で絞らない: 引数はプログラムが積んだまま (合わなければ拒むか、写すだけ)
#[flux_rs::spec(fn(&mut Windows, &mut Env, &Call16) -> Result<Reply16, End>)]
fn get_text_extent(win: &mut Windows, _env: &mut Env<'_>, call: &Call16) -> Result<Reply16, End> {
    let [dc, text, len] = call.args[..] else { return Err(state("引数の数")) };
    let args = vec![Arg::Value(win.wide_handle(dc)), Arg::Value(win.far(text)?), Arg::Value(super::thunk::signed(len)), Arg::Bytes(vec![0; 8])];
    Ok(Reply16::Flat(Flat { dll: Gdi32, name: "GetTextExtentPoint32A", args, back: AfterFlat::Extent, keep: Vec::new() }))
}

/// 下位が幅、上位が高さ。失敗なら 0。
///
/// # 契約
/// - 拒む: 写しを読めないか、書けなければ `End`
/// - 後: 下位が幅、上位が高さ。失敗なら 0 @test(sake::win16gui drawing_objects_are_described)
/// - 変える: env
/// - 失敗: 変えうる env — 写す途中で止まる
///
/// 篩型で絞らない: 値はどれでも (合わなければ拒むか、写すだけ)
#[flux_rs::spec(fn(&Windows, &mut Env, &Returned) -> Result<u32, End>)]
pub(super) fn extent_back(win: &Windows, env: &mut Env<'_>, returned: &Returned) -> Result<u32, End> {
    let [width, height] = words(&scratch(win, env, returned, 8)?)[..] else { return Err(state("SIZE")) };
    Ok(if returned.value == 0 { 0 } else { height << 16 | width & 0xFFFF })
}

/// 16 ビットの TEXTMETRIC を書いて 1。失敗なら 0。
///
/// # 契約
/// - 拒む: 引数の数が違うか、読み書きできない番地か、kome の失敗なら `End`
/// - 後: 16 ビットの TEXTMETRIC を書いて 1。失敗なら 0 @test(sake::win16gui drawing_objects_are_described)
/// - 変える: なし
///
/// 篩型で絞らない: 引数はプログラムが積んだまま (合わなければ拒むか、写すだけ)
#[flux_rs::spec(fn(&mut Windows, &mut Env, &Call16) -> Result<Reply16, End>)]
fn get_text_metrics(win: &mut Windows, _env: &mut Env<'_>, call: &Call16) -> Result<Reply16, End> {
    let [dc, far] = call.args[..] else { return Err(state("引数の数")) };
    let args = vec![Arg::Value(win.wide_handle(dc)), Arg::Bytes(vec![0; 56])];
    Ok(Reply16::Flat(Flat { dll: Gdi32, name: "GetTextMetricsA", args, back: AfterFlat::Metrics, keep: vec![far] }))
}

/// 16 ビットの TEXTMETRIC を書いて 1。失敗なら 0。
///
/// # 契約
/// - 拒む: 写しを読めないか、書けなければ `End`
/// - 後: 16 ビットの TEXTMETRIC を書いて 1。失敗なら 0 @test(sake::win16gui drawing_objects_are_described)
/// - 変える: env
/// - 失敗: 変えうる env — 写す途中で止まる
///
/// 篩型で絞らない: 値はどれでも (合わなければ拒むか、写すだけ)
#[flux_rs::spec(fn(&Windows, &mut Env, &Returned) -> Result<u32, End>)]
pub(super) fn metrics_back(win: &Windows, env: &mut Env<'_>, returned: &Returned) -> Result<u32, End> {
    let [far] = returned.keep[..] else { return Err(state("TEXTMETRIC")) };
    if returned.value == 0 { return Ok(0) }
    let bytes = scratch(win, env, returned, 56)?;
    let wide = words(&bytes);
    let (sizes, rest) = wide.split_at_checked(8).ok_or(state("TEXTMETRIC"))?;
    let [first, last, default, wrap, italic, underlined, struck, pitch, set, ..] = bytes.get(44..).ok_or(state("TEXTMETRIC"))? else { return Err(state("TEXTMETRIC")) };
    let mut out: Vec<u8> = sizes.iter().flat_map(|value| low(*value)).collect();
    out.extend([italic, underlined, struck, first, last, default, wrap, pitch, set]);
    out.extend(rest.iter().take(3).flat_map(|value| low(*value)));
    put(win, env, far, &out)?;
    Ok(1)
}
