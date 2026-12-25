//! GDI の関数。

use super::cases::Win16Case;
use super::gate::{Api16, Arg, AfterFlat, Call, Call16, Flat, Handler16, Reply16, Returned};
use super::thunk::{Outcome, Param};
use super::outside;
use crate::end::End;
use crate::win::api::Dll::Gdi32;
use crate::win::api::unsupported;
use crate::win::env::abi::{self, Guest};
use crate::win::{Env, Windows, state};

/// 引数の幅だけを変えて gdi32 の `to` を呼ぶ行。
const fn thunk(name: &'static str, params: &'static [Param], to: &'static str, answer: Outcome) -> Api16 {
    Api16 { module: "GDI", name, params, call: Call::Thunk { dll: Gdi32, name: to, answer } }
}

use Param::{Byte, Far, Handle, Int, Long, Word};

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
    Api16 { module: "GDI", name: "GETOBJECT", params: &[Handle, Int, Long], call: Call::Own(Handler16(get_object)) },
    Api16 { module: "GDI", name: "GETTEXTEXTENT", params: &[Handle, Long, Int], call: Call::Own(Handler16(get_text_extent)) },
    Api16 { module: "GDI", name: "GETTEXTMETRICS", params: &[Handle, Long], call: Call::Own(Handler16(get_text_metrics)) },
];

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
