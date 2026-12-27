//! 縁を描く DrawEdge。塗る矩形と色の計算は [`sake_user32_core::edge`]。

use sake::end::End;
use sake::guest::Va;
use sake::win::abi::{self, Guest};
use sake::win::api::{Api, FALSE, TRUE, unsupported};
use sake::win::args::{Flags, Hdc};
use sake::win::ctx::Ctx;
use sake::win::{Reply, access_violation};
use sake_gdi32::Gdi;
use sake_gdi32::look::Op;
use sake_gdi32::surface::Area;
use sake_user32_core::edge::{ADJUST, BOTTOM, FLAT, LEFT, MIDDLE, MONO, RIGHT, SOFT, TOP, edge};

use crate::cases::User32Case;
use crate::syscolor::system_color;
use crate::{Rect, User, needs};

/// 関数の表。
pub static APIS: [Api; 1] = [row!(User32, "DrawEdge", portable draw_edge)];

/// # 契約
/// - 拒む: 16 以上の縁の形、対角線 (BF_DIAGONAL) などの測っていない旗、二つ以上の塗り方、DC でないハンドル、[`needs::draw_look`] の拒むもの
/// - 後: [`edge`] の塗りを DC の論理の座標で描き、BF_ADJUST なら残りの矩形を書いて、その答えを返す。読めない矩形は access violation @test(sake::guests drawedge::the_default_host_matches_windows) @test(sake::guests drawsmall::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 描いた後で矩形を書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hdc, Va, Flags, Flags)) -> Result<Reply, End>)]
fn draw_edge(ctx: &mut Ctx<'_, '_, User>, (dc, at, shape, flags): (Hdc, Va, Flags, Flags)) -> Result<Reply, End> {
    const API: &str = "DrawEdge";
    let styles = flags.0 & (SOFT | FLAT | MONO);
    let small = u8::try_from(shape.0).ok().filter(|shape| *shape < 16);
    let Some(shape) = small else { return Err(unsupported(API, User32Case::DrawEdgeFlags)) };
    if flags.0 & !(LEFT | TOP | RIGHT | BOTTOM | MIDDLE | SOFT | ADJUST | FLAT | MONO) != 0 || styles.count_ones() > 1 {
        return Err(unsupported(API, User32Case::DrawEdgeFlags));
    }
    let eip = ctx.at().eip;
    let mut bytes = [0u8; 16];
    if let Err(fault) = abi::read_into(ctx.core().process, ctx.env(), at, &mut bytes).or_fault()? {
        return Ok(Reply::Raise(access_violation(eip, fault)));
    }
    let Rect { left, top, right, bottom } = Rect::from_bytes(bytes);
    let done = edge([left, top, right, bottom], shape, flags.0);
    let mut ops = Vec::with_capacity(done.fills.len());
    for (rect, color) in done.fills {
        let area: Area = sake_gdi32::look::device(&ctx.on::<Gdi>(), API, dc.0, rect)?;
        ops.push(Op::Fill(area, system_color(color)));
    }
    needs::draw_look(ctx, sake_gdi32::Hgdi(dc.0), &ops)?;
    if flags.0 & ADJUST != 0 {
        let mut bytes = Vec::with_capacity(16);
        for side in done.rect {
            bytes.extend_from_slice(&side.to_le_bytes());
        }
        if let Err(fault) = abi::write_bytes(ctx.core().process, ctx.env(), at, &bytes).or_fault()? {
            return Ok(Reply::Raise(access_violation(eip, fault)));
        }
    }
    Ok(Reply::Return(if done.done { TRUE } else { FALSE }))
}
