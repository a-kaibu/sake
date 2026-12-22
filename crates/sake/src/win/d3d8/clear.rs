//! Clear: 描く先を一つの色で塗る。
//!
//! 実機 (guest/d3d8init.golden・d3d8lock.golden): 矩形はビューポートと描く先の中だけを塗る。数が 0 で矩形があれば何も塗らず、数があって矩形が
//! NULL なら全てを塗る。16 ビットの色は 8 ビットの段を近い方へ丸める。

use super::image::{Shape, Spot, load, packing, store};
use super::state::{Key, State};
use super::{D3D_OK, D3d8, INVALIDCALL};
use crate::end::End;
use crate::guest::{Va, host_len};
use crate::win::Reply;
use crate::win::abi::{self, Guest};
use crate::win::api::unsupported;
use crate::win::cases::D3d8Case;
use crate::win::ctx::Ctx;
use crate::win::geom::Rect;
use crate::win::state;

/// D3DCLEAR_TARGET。
const TARGET: u32 = 1;
/// D3DCLEAR_ZBUFFER。
const ZBUFFER: u32 = 2;
/// D3DCLEAR_STENCIL。
const STENCIL: u32 = 4;
/// D3DFMT_D24S8。
const D24S8: u32 = 75;

/// 8 ビットの段 `channel` (0 から 255) を `bits` 桁にする。
///
/// # 契約
/// - 後: `channel` × (2 の `bits` 乗 - 1) ÷ 255 を近い方へ丸めた値 @test(sake::guests d3d8lock::the_default_host_matches_windows) @kani(d3d8_clear_channels)
///
/// 篩型で絞らない: 引数はどの値でも (全ての語で定まる)
#[flux_rs::spec(fn(u8, u32) -> u32)]
pub(super) fn narrowed(channel: u8, bits: u32) -> u32 {
    let most = (1u32 << bits).saturating_sub(1);
    u32::from(channel).saturating_mul(most).saturating_add(127) / 255
}

/// 色 `color` (D3DCOLOR) の、形式 `format` の描く先の画素のバイト。
///
/// # 契約
/// - 拒む: 測っていない形式なら `None`
/// - 後: X8R8G8B8 と A8R8G8B8 は色の語、R5G6B5・X1R5G5B5・A1R5G5B5・A4R4G4B4 は段ごとに丸めて詰めた語 @test(sake::guests d3d8init::the_default_host_matches_windows) @test(sake::guests d3d8lock::the_default_host_matches_windows)
///
/// 篩型で絞らない: 引数はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(u32, u32) -> Option<Vec<u8>>)]
pub(super) fn pixel(format: u32, color: u32) -> Option<Vec<u8>> {
    let [blue, green, red, alpha] = color.to_le_bytes();
    let [a, r, g, b] = match format {
        21 | 22 => return Some(color.to_le_bytes().to_vec()),
        23 => [0, 5, 6, 5],
        24 | 25 => [1, 5, 5, 5],
        26 => [4, 4, 4, 4],
        _ => return None,
    };
    let mut word = 0;
    for (channel, bits) in [(alpha, a), (red, r), (green, g), (blue, b)] {
        word = (word << bits) | narrowed(channel, bits);
    }
    let [low, high, ..] = word.to_le_bytes();
    Some(vec![low, high])
}

/// 旗 `flags` を、形式 `depth` の深度の面 (無ければ `None`) で受けるか。
///
/// # 契約
/// - 後: 知られた旗だけが一つはあり、深度は深度の面のあるとき、ステンシルは D24S8 のときだけ真 @test(sake::guests d3d8init::the_default_host_matches_windows)
///
/// 篩型で絞らない: 引数はどの値でも (全ての語で定まる)
#[flux_rs::spec(fn(u32, Option<u32>) -> bool)]
const fn takes(flags: u32, depth: Option<u32>) -> bool {
    let known = flags != 0 && flags & !(TARGET | ZBUFFER | STENCIL) == 0;
    known && (flags & ZBUFFER == 0 || depth.is_some()) && (flags & STENCIL == 0 || matches!(depth, Some(D24S8)))
}

/// 状態 `state` のビューポートの、大きさ `shape` の描く先の中の部分。
///
/// # 契約
/// - 後: ビューポートと描く先の重なり @test(sake::guests d3d8init::the_default_host_matches_windows) @test(sake::guests d3d8lock::the_default_host_matches_windows)
///
/// 篩型で絞らない: 引数はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&State, Shape) -> Rect<u32>)]
fn window(state: &State, shape: Shape) -> Rect<u32> {
    let word = |at| state.word(Key::Viewport, at);
    let view = Rect { left: word(0), top: word(1), right: word(0).saturating_add(word(2)), bottom: word(1).saturating_add(word(3)) };
    view.intersect(shape.bounds())
}

/// `count` 個の矩形 `rects` の、`window` の中の部分。
///
/// # 契約
/// - 拒む: 読めなければ `api` の `End`
/// - 後: 矩形ごとの重なり。`rects` が 0 なら `window` @test(sake::guests d3d8init::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 引数を読む途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, &str, u32, u32, Rect<u32>) -> Result<Vec<Rect<u32>>, End>)]
fn read_parts(ctx: &mut Ctx<'_, '_, D3d8>, api: &'static str, rects: u32, count: u32, window: Rect<u32>) -> Result<Vec<Rect<u32>>, End> {
    if rects == 0 {
        return Ok(vec![window]);
    }
    let mut parts = Vec::new();
    for index in 0..count {
        let at = index.checked_mul(16).and_then(|skip| rects.checked_add(skip)).ok_or(unsupported(api, D3d8Case::UnreadableArgs))?;
        let rect: Rect<i32> = abi::read_value(ctx.process(), ctx.env(), Va::new(at)).or_unsupported(api, D3d8Case::UnreadableArgs)?;
        let edge = |at: i32| at.max(0).cast_unsigned();
        parts.push(Rect { left: edge(rect.left), top: edge(rect.top), right: edge(rect.right), bottom: edge(rect.bottom) }.intersect(window));
    }
    Ok(parts)
}

/// 形 `shape` の画素 `pixels` の矩形 `part` を、画素 `pixel` で塗る。
///
/// # 契約
/// - 拒む: 並びの外へ出れば `None`
/// - 後: 矩形の全ての画素が `pixel` @test(sake::guests d3d8init::the_default_host_matches_windows) @test(sake::guests d3d8lock::the_default_host_matches_windows)
/// - 変える: pixels
/// - 失敗: 変えうる pixels — 途中の行まで塗って止まる
///
/// 篩型で絞らない: 引数はどの値でも (収まらなければ拒む)
#[flux_rs::spec(fn(&mut [u8], Shape, Rect<u32>, &[u8]) -> Option<()>)]
fn paint(pixels: &mut [u8], shape: Shape, part: Rect<u32>, pixel: &[u8]) -> Option<()> {
    let (pitch, _) = shape.rows().ok()?;
    let bytes = packing(shape.format)?.bytes;
    if part.is_empty() {
        return Some(());
    }
    let row = pixel.repeat(host_len(part.right.checked_sub(part.left)?));
    for y in part.top..part.bottom {
        let start = host_len(y.checked_mul(pitch)?.checked_add(part.left.checked_mul(bytes)?)?);
        pixels.get_mut(start..start.checked_add(row.len())?)?.copy_from_slice(&row);
    }
    Some(())
}

/// IDirect3DDevice8::Clear — 深度とステンシルの値を読む方法は無い。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でない、測っていない形式の色、Lock できる深度の面の深度、読めない矩形なら `End`
/// - 後: 描く先の矩形を色で塗って D3D_OK。受けない旗は何も塗らず INVALIDCALL @test(sake::guests d3d8init::the_default_host_matches_windows) @test(sake::guests d3d8lock::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 塗った画素を書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (u32, u32, u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn clear(ctx: &mut Ctx<'_, '_, D3d8>, (this, count, rects, flags, color, _z, _stencil): (u32, u32, u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice8::Clear";
    let device = ctx.dll().device(API, this)?;
    let (target, depth) = (device.target, device.depth);
    let shape = ctx.dll().image(API, target)?.shape;
    let area = window(&ctx.dll().device(API, this)?.state, shape);
    let depth = depth.map(|depth| ctx.dll().image(API, depth)).transpose()?;
    if !takes(flags, depth.map(|depth| depth.shape.format)) {
        return Ok(Reply::Return(INVALIDCALL));
    }
    if flags & ZBUFFER != 0 && depth.is_some_and(|depth| depth.base().is_some()) {
        return Err(unsupported(API, D3d8Case::ClearFormat));
    }
    let parts = read_parts(ctx, API, rects, count, area)?;
    if flags & TARGET != 0 {
        let pixel = pixel(shape.format, color).ok_or(unsupported(API, D3d8Case::ClearFormat))?;
        let mut pixels = load(ctx, API, Spot::Object(target))?;
        for part in parts {
            paint(&mut pixels, shape, part, &pixel).ok_or(state("塗る矩形"))?;
        }
        store(ctx, API, Spot::Object(target), pixels)?;
    }
    Ok(Reply::Return(D3D_OK))
}
