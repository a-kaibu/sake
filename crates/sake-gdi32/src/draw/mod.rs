//! 描画の関数: PatBlt・BitBlt・SetPixel・GetPixel・FillRect、原点、clip、GdiFlush。
//!
//! 描く範囲は装置の座標で、面の全体と clip の矩形の重なりへ切る。画素は DIB のメモリの行の帯を
//! 読み、書き換えて書き戻す (ゲストが直に書いた内容も、そのまま次の描画が見る)。ウィンドウの DC の
//! 画素は、ウィンドウのクライアントの面 (32 ビット、上から下への行) にある。

mod blend;
mod blit;
mod clip;
mod dib_blit;
mod pixel;
mod raw;
mod rect;
mod strip;
pub(crate) mod texts;
#[cfg(kani)]
mod proofs;

pub use self::blend::{alpha_blend, fill_gradient, over, transparent_blt};
use self::blit::blit;
pub use self::dib_blit::stretch_di_bits;
pub(super) use self::clip::*;
pub(super) use self::dib_blit::*;
pub(super) use self::pixel::*;
pub use self::raw::{lend, lend_unclipped, program_clip, put_raw_rows, raw_rows, read_lent, write_lent};
pub use sake_gdi32_core::lending::{Lent, Sheet};
pub use self::clip::{ClassBrush, erase_background};
use sake_raster::geom::Size;
use crate::windowed::Pane;
use crate::mapping::Mapped as _;
pub use self::pixel::draw_bitmap;
pub use self::strip::{Copied, Grain, Place, Share, Side, Stamp, copied_bitmap, edit_strip, holds_color, make_strip, mix_strip, stamp_strip, strip_depth, strip_pixels, strip_size, tint_strip};
pub use self::rect::{draw_focus_rect, fill_rect, frame_rect, invert_rect};

use crate::colorref::ColorRef;
use sake_gdi32_core::canvas;
use sake_gdi32_core::drawing;
use sake::win::args::Hdc;
pub(super) use sake_gdi32_core::canvas::{Pixels, Target};
use sake::win::step::Halt;
use crate::cases::Gdi32Case;
use sake::guest::Va;
use sake::win::ctx::Ctx;
use crate::Gdi;
use sake::win::abi::{self, Guest};
pub(super) use super::api::dc_ref_of;
use sake_gdi32_core::paint::signed_area;
use super::surface::{Area, Band, Depth, Layout, Quad, Region, Rgb, SRCCOPY, from_raw, to_raw};
use sake_gdi32_core::brushing;
pub(super) use sake_gdi32_core::brushing::Pattern;
use self::pixel::Mix;
use super::{Bitmap, Brush, DcState, Format, Hgdi, Surface, device};
use sake::end::End;
use sake::win::api::{FALSE, unsupported};
use sake::win::{Reply, state};

/// PATCOPY の番号。
pub(super) const PATCOPY: u8 = 0xF0;
/// FillRect のブラシのうち、システムの色の番号 (COLOR_* + 1) として扱われる値の上限。
const SYSTEM_COLORS: u32 = 0x1F;

/// DC と、その DC が描く画素。
pub(super) fn draw_target(ctx: &Ctx<'_, '_, Gdi>, api: &'static str, handle: u32) -> Result<Target, End> {
    drawing::draw_target(ctx.dll(), Hdc(handle)).map_err(|halt| stopped(api, halt))
}

/// 状態 `current` の DC と、その DC が描く画素。
fn target_of(ctx: &Ctx<'_, '_, Gdi>, api: &'static str, current: &DcState) -> Result<Target, End> {
    drawing::target_on(ctx.dll(), current).map_err(|halt| stopped(api, halt))
}

/// 描画の core が止まった訳の終わり方。
pub(crate) fn stopped(api: &'static str, halt: Halt) -> End {
    match halt {
        Halt::Refused(case) => unsupported(api, case),
        Halt::Fault(_) => state("描画のメモリの障害"),
        other @ (Halt::Storage(_) | Halt::Broken(_) | Halt::Exhausted(_)) => sake::win::step::ended(api, other),
    }
}

/// 転送元の DC と、その DC から読む画素。
///
/// # 契約
/// - 拒む: [`draw_target`] の拒む DC、既定の 1x1 のビットマップを選んだ DC、ウィンドウの全体の DC なら `End`
/// - 後: [`draw_target`] の答え
#[flux_rs::spec(fn(&Ctx<Gdi>, &str, u32) -> Result<Target, End>)]
pub(super) fn source_target(ctx: &Ctx<'_, '_, Gdi>, api: &'static str, handle: u32) -> Result<Target, End> {
    let source = draw_target(ctx, api, handle)?;
    match source.pixels {
        Pixels::Nowhere { .. } => Err(unsupported(api, Gdi32Case::DefaultMonoBitmapSource)),
        Pixels::Window { pane: Pane::Whole(_), .. } => Err(unsupported(api, Gdi32Case::WholeWindowRead)),
        Pixels::Guest(_) | Pixels::Window { .. } | Pixels::Device { .. } => Ok(source),
    }
}

/// DC が、作ったばかりの DC の既定の 1x1 のビットマップを選んでいるか。
///
/// 0 の幅か高さで作るビットマップもこの標準のビットマップになる。
///
/// # 契約
/// - 後: メモリ DC で、選んでいるビットマップが装置のビットマップでも DIB セクションでもなければ `true`。DC でなければ `false` @test(sake::guests bmpmake::the_default_host_matches_windows)
pub(super) fn selects_default_bitmap(gdi: &Gdi, handle: u32) -> bool {
    drawing::transfer::selects_default_bitmap(gdi, Hdc(handle))
}

/// 論理の点と大きさの装置の矩形 ([`signed_area`])。
fn area(api: &'static str, dc: &DcState, x: u32, y: u32, width: u32, height: u32) -> Result<Area, End> {
    let at = dc.shift(api)?.point(x.cast_signed(), y.cast_signed());
    Ok(signed_area(at, Size { width: width.cast_signed(), height: height.cast_signed() }))
}

/// 矩形 `area` (面の中) を含む行の帯。
fn band_of(pixels: &Pixels, area: Area) -> Result<Band, End> {
    canvas::band_of(pixels, area).map_err(|halt| stopped("GDI の描画", halt))
}

/// 帯を読む。
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &Pixels, Band) -> Result<Vec<u8>, End>)]
fn read_target_band(ctx: &mut Ctx<'_, '_, Gdi>, pixels: &Pixels, band: Band) -> Result<Vec<u8>, End> {
    let process = ctx.core().process;
    let (gdi, _, _, env) = ctx.layers();
    canvas::read(gdi, &mut sake::win::step::Guest::new(env, process), pixels, band).map_err(|halt| stopped("GDI の描画", halt))
}

/// 転送元を使わない ROP で、論理の矩形を塗る。
///
/// # 契約
/// - 拒む: パターンを使う ROP で `pattern` が拒めば `End`。帯を読み書きできなければ `End`
/// - 後: clip と重なる部分が無いか、パターンを使う ROP で中空のブラシなら何もしない @test(sake::guests hollowfill::the_default_host_matches_windows)。あれば重なる矩形ごとに、各画素を ROP (パターン、転送元 0、転送先) の値にする
/// - 失敗: 変えうる ctx — 前の矩形を塗った後で止まる
/// - 順序: 重なる矩形を順に塗る
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, &Target, Area, Brush, u8) -> Result<(), End>)]
pub(super) fn fill(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, target: &Target, area: Area, brush: Brush, code: u8) -> Result<(), End> {
    fill_region(ctx, api, target, &target.clip.intersect(area), brush, code)
}

/// clip の中の領域 `clipped` を、選んだブラシ `brush` と ROP の番号 `code` で塗る。
fn fill_region(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, target: &Target, clipped: &Region, brush: Brush, code: u8) -> Result<(), End> {
    let process = ctx.core().process;
    let (gdi, _, _, env) = ctx.layers();
    brushing::fill(gdi, &mut sake::win::step::Guest::new(env, process), target, clipped, brush, code).map_err(|halt| stopped(api, halt))
}

/// 面の中の空でない矩形 `area` の各画素を `pixel(x, y, 転送先)` の値にする。
pub(super) fn paint<F: FnMut(u32, u32, u32) -> Result<u32, End>>(ctx: &mut Ctx<'_, '_, Gdi>, pixels: &Pixels, area: Area, pixel: F) -> Result<(), End> {
    let process = ctx.core().process;
    let (gdi, _, _, env) = ctx.layers();
    brushing::paint(gdi, &mut sake::win::step::Guest::new(env, process), pixels, area, pixel, |halt| stopped("GDI の描画", halt))
}

/// RECT を読んで 4 つの語にする。
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, u32) -> Result<[i32; 4], End>)]
fn read_rect(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, rect: u32) -> Result<[i32; 4], End> {
    let bytes = abi::read_vec(ctx.core().process, ctx.env(), Va::new(rect), 16).or_unsupported(api, Gdi32Case::UnreadableRect)?;
    let mut words = [0; 4];
    for (slot, part) in words.iter_mut().zip(bytes.as_chunks::<4>().0) {
        *slot = i32::from_le_bytes(*part);
    }
    Ok(words)
}

/// RECT を 4 語目 (+0xc) から読む。FrameRect・InvertRect・CreateRectRgnIndirect はこの順で読むので、読めない RECT は
/// +0xc の語が最初に届く不通の番地の access violation になる (guest/gdibadptr.golden の framer・invertr・crri)。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: [左, 上, 右, 下]。読めなければ呼び出したスレッドの access violation の答え @test(sake::guests gdibadptr::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, Va) -> Result<Result<[i32; 4], Reply>, End>)]
pub(crate) fn read_rect_bottom_first(ctx: &mut Ctx<'_, '_, Gdi>, rect: Va) -> Result<Result<[i32; 4], Reply>, End> {
    let bottom = match ctx.read_or_raise::<[u8; 4]>(rect.wrapping_add(12))? {
        Ok(bytes) => i32::from_le_bytes(bytes),
        Err(reply) => return Ok(Err(reply)),
    };
    Ok(ctx.read_or_raise::<[u8; 12]>(rect)?.map(|bytes| [0, 1, 2].map(|word| sake::win::api::le_i32_at(&bytes, word))).map(|[left, top, right]| [left, top, right, bottom]))
}

/// RECT を読んで左右・上下を正規化する。
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, u32) -> Result<[i32; 4], End>)]
fn read_rect_normalized(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, rect: u32) -> Result<[i32; 4], End> {
    let [mut left, mut top, mut right, mut bottom] = read_rect(ctx, api, rect)?;
    if right < left {
        std::mem::swap(&mut left, &mut right);
    }
    if bottom < top {
        std::mem::swap(&mut top, &mut bottom);
    }
    Ok([left, top, right, bottom])
}

#[cfg(test)]
mod tests;
