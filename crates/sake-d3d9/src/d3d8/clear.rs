//! Clear: 描く先を一つの色で塗る。
//!
//! 実機 (guest/d3d8init.golden・d3d8lock.golden): 矩形はビューポートと描く先の中だけを塗る。数が 0 で矩形があれば何も塗らず、数があって矩形が
//! NULL なら全てを塗る。16 ビットの色は 8 ビットの段を近い方へ丸める。

use sake::win::args::{Color, ComObject, DataLength, Flags, Number, SingleBits};
use super::draw::{grain, put_depths, take_depths};
use super::image::{Shape, Spot, load, packing, store};
use super::state::{Key, State};
use super::{D3D_OK, D3d8, INVALIDCALL};
use sake::end::End;
use sake::guest::{Va, host_len};
use sake::win::Reply;
use sake::win::abi::{self, Guest};
use sake::win::api::unsupported;
use crate::d3d8::cases::D3d8Case;
use sake::win::ctx::Ctx;
use sake_raster::fixed3d::Format;
use sake_raster::geom::Rect;
use sake::win::state;
use sake_d3d9_core::d3d8::pipeline::D24S8;

/// D3DCLEAR_TARGET。
const TARGET: u32 = 1;
/// D3DCLEAR_ZBUFFER。
const ZBUFFER: u32 = 2;
/// D3DCLEAR_STENCIL。
const STENCIL: u32 = 4;

/// 旗 `flags` を、形式 `depth` の深度の面 (無ければ `None`) で受けるか。
///
/// # 契約
/// - 後: 知られた旗だけが一つはあり、深度は深度の面のあるとき、ステンシルは D24S8 のときだけ真 @test(sake::guests d3d8init::the_default_host_matches_windows)
///
/// 篩型で絞らない: 引数はどの値でも (全ての語で定まる)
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

/// 一行が `width` 画素の深度の面の画素 `pixels` の矩形 `parts` を塗る。`bits` は変える桁、`word` は塗る語。
///
/// # 契約
/// - 後: 矩形の画素の `bits` の桁が `word` の桁 @test(sake::guests d3d8scene::the_default_host_matches_windows)
/// - 変える: pixels
///
/// 篩型で絞らない: 引数はどの値でも (外の画素は無い)
#[flux_rs::spec(fn(&mut [u32], u32, &[Rect<u32>], (u32, u32)))]
fn bury(pixels: &mut [u32], width: u32, parts: &[Rect<u32>], (bits, word): (u32, u32)) {
    for part in parts.iter().filter(|part| !part.is_empty()) {
        for y in part.top..part.bottom {
            let start = host_len(y).saturating_mul(host_len(width));
            if let Some(row) = pixels.get_mut(start.saturating_add(host_len(part.left))..start.saturating_add(host_len(part.right))) {
                for pixel in row {
                    *pixel = (*pixel & !bits) | (word & bits);
                }
            }
        }
    }
}

/// IDirect3DDevice8::Clear。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でない、測っていない形式の色、Lock できる深度の面の深度、読めない矩形なら `End`
/// - 後: 描く先の矩形を色で、深度の面の矩形を深度とステンシルの値で塗って D3D_OK。受けない旗は何も塗らず INVALIDCALL @test(sake::guests d3d8init::the_default_host_matches_windows) @test(sake::guests d3d8lock::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 塗った画素を書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (ComObject, DataLength, Va, Flags, Color, SingleBits, Number)) -> Result<Reply, End>)]
pub(super) fn clear(ctx: &mut Ctx<'_, '_, D3d8>, (this, count, rects, flags, color, z, stencil): (ComObject, DataLength, Va, Flags, Color, SingleBits, Number)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice8::Clear";
    let device = ctx.dll().device(API, this.0)?;
    let (target, under) = (device.target, device.depth);
    let shape = ctx.dll().image(API, target)?.shape;
    let area = window(&ctx.dll().device(API, this.0)?.state, shape);
    let form = under.map(|depth| ctx.dll().image(API, depth)).transpose()?.map(|depth| depth.shape.format);
    if !takes(flags.0, form) {
        return Ok(Reply::Return(INVALIDCALL));
    }
    let parts = read_parts(ctx, API, rects.get(), count.0, area)?;
    if flags.0 & TARGET != 0 {
        let pixel = Format::of(shape.format).ok_or(unsupported(API, D3d8Case::ClearFormat))?.cleared(color.0);
        let mut pixels = load(ctx, API, Spot::Object(target))?;
        for part in &parts {
            paint(&mut pixels, shape, *part, &pixel).ok_or(state("塗る矩形"))?;
        }
        store(ctx, API, Spot::Object(target), pixels)?;
    }
    if let (Some(depth), Some(form), true) = (under, form, flags.0 & (ZBUFFER | STENCIL) != 0) {
        let deep = grain(form).ok_or(unsupported(API, D3d8Case::ClearFormat))?.depth(f32::from_bits(z.0));
        let bits = if flags.0 & ZBUFFER == 0 { 0 } else { !0xFF } | if flags.0 & STENCIL == 0 { 0 } else { 0xFF };
        let width = ctx.dll().image(API, depth)?.shape.width;
        let mut depths = take_depths(ctx, API, depth)?;
        bury(&mut depths, width, &parts, (bits, (deep << 8) | (stencil.0 & 0xFF)));
        put_depths(ctx, API, depth, depths)?;
    }
    Ok(Reply::Return(D3D_OK))
}
