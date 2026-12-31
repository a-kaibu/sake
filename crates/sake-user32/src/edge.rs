//! 縁を描く DrawEdge と、部品の絵を描く DrawFrameControl。塗る矩形と色の計算は [`sake_user32_core::edge`] と
//! [`sake_user32_core::framectl`]。

use sake::end::End;
use sake::guest::Va;
use sake::win::abi::{self, Guest};
use sake::win::api::{Api, FALSE, TRUE, unsupported};
use sake::win::args::{Flags, Hdc};
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::{Reply, access_violation};
use sake_gdi32::Gdi;
use sake_gdi32::look::Op;
use sake_gdi32::surface::Area;
use sake_user32_core::edge::{ADJUST, BOTTOM, FLAT, LEFT, MIDDLE, MONO, RIGHT, SOFT, TOP, edge};
use sake_user32_core::framectl::{self, Asked, HILIGHT};

use crate::cases::User32Case;
use crate::rects::rect_or_raise;
use crate::syscolor::system_color;
use crate::{Rect, User, needs};

/// 関数の表。
pub static APIS: [Api; 2] = [row!(User32, "DrawEdge", portable draw_edge), row!(User32, "DrawFrameControl", portable draw_frame_control)];

/// 番地 `at` の RECT の左・上・右・下。
///
/// # 契約
/// - 拒む: [`rect_or_raise`] の拒むもの
/// - 後: [`rect_or_raise`] と同じ @test(sake::guests drawedge::the_default_host_matches_windows)
fn sides_or_raise(ctx: &mut Ctx<'_, '_, User>, at: Va) -> Result<Result<[i32; 4], Reply>, End> {
    Ok(rect_or_raise(ctx, at)?.map(|Rect { left, top, right, bottom }| [left, top, right, bottom]))
}

/// 四つの辺 `sides` を番地 `at` の RECT に書く。書けなければ呼び出し元へ返す access violation の答え。
///
/// # 契約
/// - 拒む: メモリの外の理由で書けなければ `End`
/// - 後: 書けたら `None` @test(sake::guests drawedge::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 途中まで書いて止まる
fn write_rect(ctx: &mut Ctx<'_, '_, User>, at: Va, sides: [i32; 4]) -> Result<Option<Reply>, End> {
    let eip = ctx.at().eip;
    let mut bytes = Vec::with_capacity(16);
    for side in sides {
        bytes.extend_from_slice(&side.to_le_bytes());
    }
    let written = abi::write_bytes(ctx.core().process, ctx.env(), at, &bytes).or_fault()?;
    Ok(written.err().map(|fault| Reply::Raise(access_violation(eip, fault))))
}

/// DC の論理の座標の矩形 `sides` の、装置の座標の範囲。
///
/// # 契約
/// - 拒む: [`sake_gdi32::look::device`] の拒むもの
/// - 後: [`sake_gdi32::look::device`] と同じ @test(sake::guests drawedge::the_default_host_matches_windows)
fn area(ctx: &mut Ctx<'_, '_, User>, api: &'static str, dc: Hdc, sides: [i32; 4]) -> Result<Area, End> {
    sake_gdi32::look::device(&ctx.on::<Gdi>(), api, dc.0, sides)
}

/// # 契約
/// - 拒む: 16 以上の縁の形、対角線 (BF_DIAGONAL) などの測っていない旗、二つ以上の塗り方、DC でないハンドル、[`needs::draw_look`] の拒むもの
/// - 後: [`edge`] の塗りを DC の論理の座標で描き、BF_ADJUST なら残りの矩形を書いて、その答えを返す。読めない矩形は access violation @test(sake::guests drawedge::the_default_host_matches_windows) @test(sake::guests drawsmall::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 描いた後で矩形を書けずに止まる
#[flux_rs::spec(fn(&mut Ctx<User>, (Hdc, Va, Flags, Flags)) -> Result<Reply, End>)]
fn draw_edge(ctx: &mut Ctx<'_, '_, User>, (dc, at, shape, flags): (Hdc, Va, Flags, Flags)) -> Result<Reply, End> {
    const API: &str = "DrawEdge";
    let styles = sake_user32_core::masks::Mask(SOFT | FLAT | MONO).kept(flags.0);
    let small = u8::try_from(shape.0).ok().filter(|shape| *shape < 16);
    let Some(shape) = small else { return Err(unsupported(API, User32Case::DrawEdgeFlags)) };
    if flags.0 & !(LEFT | TOP | RIGHT | BOTTOM | MIDDLE | SOFT | ADJUST | FLAT | MONO) != 0 || styles.count_ones() > 1 {
        return Err(unsupported(API, User32Case::DrawEdgeFlags));
    }
    let sides = match sides_or_raise(ctx, at)? {
        Ok(sides) => sides,
        Err(raise) => return Ok(raise),
    };
    let done = edge(sides, shape, flags.0);
    let mut ops = Vec::with_capacity(done.fills.len());
    for (rect, color) in done.fills {
        ops.push(Op::Fill(area(ctx, API, dc, rect)?, system_color(color)));
    }
    needs::draw_look(ctx, sake_gdi32::Hgdi(dc.0), &ops)?;
    if flags.0 & ADJUST != 0
        && let Some(raise) = write_rect(ctx, at, done.rect)?
    {
        return Ok(raise);
    }
    Ok(Reply::Return(if done.done { TRUE } else { FALSE }))
}

/// # 契約
/// - 拒む: 測っていない種類と状態 ([`framectl::read`])、大きすぎる矢印、DC でないハンドル、[`needs::draw_look`] の拒むもの
/// - 後: [`framectl::frame`] の塗りを描き、DFCS_ADJUSTRECT なら内側の矩形を書いて、その答えを返す。描けた矢印は LastError を 0 にする。
///   読めない矩形は access violation @test(sake::guests drawframe::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 描いた後で矩形を書けずに止まる
#[flux_rs::spec(fn(&mut Ctx<User>, (Hdc, Va, Flags, Flags)) -> Result<Reply, End>)]
fn draw_frame_control(ctx: &mut Ctx<'_, '_, User>, (dc, at, kind, state): (Hdc, Va, Flags, Flags)) -> Result<Reply, End> {
    const API: &str = "DrawFrameControl";
    let refuse = || unsupported(API, User32Case::FrameControlState);
    let Some(control) = framectl::read(Asked { kind: kind.0, state: state.0 }) else { return Err(refuse()) };
    let sides = match sides_or_raise(ctx, at)? {
        Ok(sides) => sides,
        Err(raise) => return Ok(raise),
    };
    let Some(drawn) = framectl::frame(control, sides) else { return Err(refuse()) };
    let mut ops = Vec::new();
    for (rect, color) in drawn.fills {
        ops.push(Op::Fill(area(ctx, API, dc, rect)?, system_color(color)));
    }
    if let Some(rect) = drawn.checker {
        ops.push(Op::Checker(area(ctx, API, dc, rect)?, system_color(HILIGHT)));
    }
    for (rect, color) in drawn.glyphs {
        ops.push(Op::Fill(area(ctx, API, dc, rect)?, system_color(color)));
    }
    needs::draw_look(ctx, sake_gdi32::Hgdi(dc.0), &ops)?;
    if control.adjusts()
        && let Some(raise) = write_rect(ctx, at, drawn.rect)?
    {
        return Ok(raise);
    }
    if drawn.done && control.is_arrow() {
        ctx.set_last_error(WinError::SUCCESS)?;
    }
    Ok(Reply::Return(if drawn.done { TRUE } else { FALSE }))
}
