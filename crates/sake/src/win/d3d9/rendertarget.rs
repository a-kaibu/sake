//! 描く先: CreateRenderTarget・SetRenderTarget・視野と、使えるテクスチャのメモリの量。
//!
//! 実機 (guest/d3d9frame.golden・guest/d3d9view.golden): 描く先を据えると、同じ面でも視野はその面の全体になる。据えた面の見せる参照は
//! 増えず、参照が 0 になっても外すまで残る ([`super::object`])。描く先にできない面と NULL は D3DERR_INVALIDCALL で何も変えない。

use super::bits::X8R8G8B8;
use super::device::{ONE, TARGETS, USAGE_RENDERTARGET};
use super::image::{Image, POOL_DEFAULT, Shape, get_words, put_words};
use super::object::{Kind, Surface, give_child, settle};
use super::texture::LARGEST;
use super::{D3D_OK, D3d9, INVALIDCALL};
use crate::end::End;
use crate::win::Reply;
use crate::win::api::unsupported;
use crate::win::cases::D3d9Case;
use crate::win::ctx::Ctx;
use crate::win::geom::Rect;

/// 視野の奥と手前の深度の、最も小さい隔たり。
const THINNEST: f32 = 0.001;

/// 描く先の中の、描くことと塗ることを収める範囲 (D3DVIEWPORT9)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Viewport {
    /// 左・上・幅・高さ・最も手前と最も奥の深度 (単精度のビット)。
    words: [u32; 6],
}

impl Viewport {
    /// 形 `shape` の面の全体。深度は 0 から 1。
    ///
    /// # 契約
    /// - 後: 左上 0 で面の大きさの範囲 @kani(d3d9_viewport_areas) @test(sake::guests d3d9frame::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 大きさはどの値でも (写すだけ)
    #[flux_rs::spec(fn(Shape) -> Self)]
    pub(super) const fn whole(shape: Shape) -> Self {
        Viewport { words: [0, 0, shape.width, shape.height, 0, ONE] }
    }

    /// 渡された D3DVIEWPORT9 の視野。奥が手前より [`THINNEST`] 以上深くなければ、奥が半分以上なら手前を、他は奥を動かして隔てる。
    ///
    /// # 契約
    /// - 後: 範囲は渡した語のまま。深度は隔たりが足りていれば渡した語のまま、足りなければ冒頭の規則で動かした組 @test(sake::guests d3d9view::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 語はどの値でも (全ての語で定まる)
    #[flux_rs::spec(fn([u32; 6]) -> Self)]
    fn new(words: [u32; 6]) -> Self {
        let [left, top, width, height, near, far] = words;
        let (from, to) = (f32::from_bits(near), f32::from_bits(far));
        let (near, far) = if to - from < THINNEST {
            if to >= 0.5 { ((to - THINNEST).to_bits(), far) } else { (near, (from + THINNEST).to_bits()) }
        } else {
            (near, far)
        };
        Viewport { words: [left, top, width, height, near, far] }
    }

    /// 形 `shape` の面の中の、この視野の画素の範囲。
    ///
    /// # 契約
    /// - 後: 視野と面の両方に入る画素の全て。無ければ空の矩形 @kani(d3d9_viewport_areas) @test(sake::guests d3d9view::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 範囲はどの値でも (面の中へ切る)
    #[flux_rs::spec(fn(Self, Shape) -> Rect<u32>)]
    pub(super) fn area(self, shape: Shape) -> Rect<u32> {
        let [left, top, width, height, _, _] = self.words;
        // 左と上は符号のある数で、面の左や上の外からも始まる。
        let span = |start: u32, len: u32| match start.cast_signed() {
            before @ ..0 => (0, len.saturating_sub(before.unsigned_abs())),
            0.. => (start, start.saturating_add(len)),
        };
        let ((left, right), (top, bottom)) = (span(left, width), span(top, height));
        Rect { left, top, right, bottom }.overlap(shape.bounds()).unwrap_or_default()
    }

    /// 形 `shape` の面の中の、三角形を描く画素の範囲。
    ///
    /// # 契約
    /// - 後: 面の左か上の外から始まる視野なら空、他は [`Viewport::area`] @kani(d3d9_viewport_areas) @test(sake::guests d3d9view::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 範囲はどの値でも (面の中へ切る)
    #[flux_rs::spec(fn(Self, Shape) -> Rect<u32>)]
    pub(super) fn drawn(self, shape: Shape) -> Rect<u32> {
        let [left, top, _, _, _, _] = self.words;
        if left.cast_signed() < 0 || top.cast_signed() < 0 { Rect::default() } else { self.area(shape) }
    }

    /// 形 `shape` の面の左上から始まり、面からはみ出さないか。
    ///
    /// # 契約
    /// - 後: 左と上が 0 で、幅と高さが面以下なら真 @kani(d3d9_viewport_areas) @test(sake::guests d3d9shade::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 範囲はどの値でも (比べるだけ)
    #[flux_rs::spec(fn(Self, Shape) -> bool)]
    pub(super) const fn cornered(self, shape: Shape) -> bool {
        let [left, top, width, height, _, _] = self.words;
        left == 0 && top == 0 && width <= shape.width && height <= shape.height
    }
}

/// IDirect3DDevice9::GetViewport。
///
/// # 契約
/// - 拒む: 装置でないか、書けない出力先なら `End`
/// - 後: `out` に今の視野の D3DVIEWPORT9 @test(sake::guests d3d9init::the_default_host_matches_windows) @test(sake::guests d3d9frame::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (u32, u32)) -> Result<Reply, End>)]
pub(super) fn get_viewport(ctx: &mut Ctx<'_, '_, D3d9>, (this, out): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice9::GetViewport";
    let words = ctx.dll().device(API, this)?.viewport.words;
    put_words(ctx, API, out, &words)?;
    Ok(Reply::Return(D3D_OK))
}

/// IDirect3DDevice9::SetViewport。
///
/// # 契約
/// - 拒む: 装置でないか、読めない視野なら `End`
/// - 後: 視野は渡した六語の [`Viewport::new`] @test(sake::guests d3d9frame::the_default_host_matches_windows) @test(sake::guests d3d9view::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために `Env::mem` で書き換えられる形で借りる。装置は変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (u32, u32)) -> Result<Reply, End>)]
pub(super) fn set_viewport(ctx: &mut Ctx<'_, '_, D3d9>, (this, from): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice9::SetViewport";
    ctx.dll().device(API, this)?;
    let words = get_words(ctx, API, from)?;
    ctx.dll_mut().device_mut(API, this)?.viewport = Viewport::new(words);
    Ok(Reply::Return(D3D_OK))
}

/// IDirect3DDevice9::SetRenderTarget。
///
/// # 契約
/// - 拒む: 装置でない、1 番から 4 番、NULL でも面でもないものなら `End`
/// - 後: 描く先にできる面なら 0 番の描く先はその面、視野はその全体で D3D_OK。前の描く先は、参照が無ければ消える。4 番を超える番号・NULL・描く先にできない面なら INVALIDCALL で何も変わらない @test(sake::guests d3d9frame::the_default_host_matches_windows) @test(sake::guests d3d9view::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 据え替えた後で前の描く先を消す途中で止まる
/// - 順序: 据え替えてから前の描く先を消す
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn set_render_target(ctx: &mut Ctx<'_, '_, D3d9>, (this, index, surface): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice9::SetRenderTarget";
    ctx.dll().device(API, this)?;
    match index {
        0 => {}
        1..=TARGETS => return Err(unsupported(API, D3d9Case::TargetIndex)),
        _ => return Ok(Reply::Return(INVALIDCALL)),
    }
    if surface == 0 {
        return Ok(Reply::Return(INVALIDCALL));
    }
    let shape = ctx.dll().image(API, surface)?.shape;
    if shape.usage & USAGE_RENDERTARGET == 0 {
        return Ok(Reply::Return(INVALIDCALL));
    }
    let device = ctx.dll_mut().device_mut(API, this)?;
    let before = std::mem::replace(&mut device.target, surface);
    device.viewport = Viewport::whole(shape);
    let before = ctx.dll().keeper(before);
    settle(ctx, API, before)?;
    Ok(Reply::Return(D3D_OK))
}

/// IDirect3DDevice9::CreateRenderTarget。
///
/// # 契約
/// - 拒む: 装置でない、共有のハンドル、標本を重ねる面、X8R8G8B8 でない形式、16384 より大きい一辺、書けない出力先、尽きた資源なら `End`
/// - 後: 一辺が 0 なら INVALIDCALL と NULL、他は参照 1 の、画素の全て 0 の新しい描く先の面 @test(sake::guests d3d9frame::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 面を作った後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, [u32; 9]) -> Result<Reply, End>)]
pub(super) fn create_render_target(ctx: &mut Ctx<'_, '_, D3d9>, [this, width, height, format, samples, quality, lockable, out, shared]: [u32; 9]) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice9::CreateRenderTarget";
    ctx.dll().device(API, this)?;
    if shared != 0 {
        return Err(unsupported(API, D3d9Case::SharedHandle));
    }
    if (format, samples, quality) != (X8R8G8B8, 0, 0) || width > LARGEST || height > LARGEST {
        return Err(unsupported(API, D3d9Case::TargetShape));
    }
    if width == 0 || height == 0 {
        put_words(ctx, API, out, &[0])?;
        return Ok(Reply::Return(INVALIDCALL));
    }
    let mut image = Image::hosted(Shape { format, usage: USAGE_RENDERTARGET, pool: POOL_DEFAULT, width, height })?;
    image.lockable = lockable != 0;
    give_child(ctx, API, this, Kind::Surface(Surface::Own { device: this, image }), out)
}

/// 装置の持つテクスチャのメモリの量 (バイト)。実機の答えは装置ごとに違い、CI の Windows の値。
const TEXTURE_MEMORY: u64 = 1 << 32;
/// 答えの刻み (バイト)。
const MEMORY_STEP: u64 = 1 << 20;
/// 答えの最大: 32 ビットに収まる最大の [`MEMORY_STEP`] の倍数。
const MOST_MEMORY: u64 = 0xFFF0_0000;

/// DEFAULT の資源が `used` バイトのときの、使えるテクスチャのメモリの答え。
///
/// # 契約
/// - 後: 装置のメモリから `used` を引いた量に最も近い 1 MiB の倍数。32 ビットに収まらなければ収まる最大の倍数 @test(sake::guests d3d9view::the_default_host_matches_windows) @kani(d3d9_texture_memory)
///
/// 篩型で絞らない: 量はどの値でも (装置のメモリより多ければ 0)
#[flux_rs::spec(fn(u64) -> u32)]
fn texture_memory_left(used: u64) -> u32 {
    let left = TEXTURE_MEMORY.saturating_sub(used).saturating_add(MEMORY_STEP / 2);
    let steps = left.checked_div(MEMORY_STEP).unwrap_or(0).saturating_mul(MEMORY_STEP);
    let [first, second, third, fourth, ..] = steps.min(MOST_MEMORY).to_le_bytes();
    u32::from_le_bytes([first, second, third, fourth])
}

/// IDirect3DDevice9::GetAvailableTextureMem。
///
/// # 契約
/// - 拒む: 装置でないか、資源のバイト数が 32 ビットに収まらなければ `End`
/// - 後: 装置の DEFAULT の資源のバイト数の [`texture_memory_left`] @test(sake::guests d3d9frame::the_default_host_matches_windows) @test(sake::guests d3d9view::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (u32,)) -> Result<Reply, End>)]
pub(super) fn get_available_texture_mem(ctx: &mut Ctx<'_, '_, D3d9>, (this,): (u32,)) -> Result<Reply, End> {
    ctx.dll().device("IDirect3DDevice9::GetAvailableTextureMem", this)?;
    Ok(Reply::Return(texture_memory_left(ctx.dll().video_bytes(this)?)))
}

#[cfg(kani)]
mod proofs;
