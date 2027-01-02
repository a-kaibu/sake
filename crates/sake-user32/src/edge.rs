//! 縁を描く DrawEdge と、部品の絵を描く DrawFrameControl。処理と塗る矩形の計算は [`sake_user32_core::edge`] と
//! [`sake_user32_core::framectl`]。ここは DC に塗る。

use core::fmt::Debug;

use sake::end::End;
use sake::win::api::Api;
use sake::win::ctx::Ctx;
use sake::win::state;
use sake::win::step::{Arrived, Carried, Carry, Guest, Keep};
use sake_gdi32::Gdi;
use sake_gdi32::look::Op;
use sake_gdi32::surface::{Area, Rgb};
use sake_save::Save;
use sake_user32_core::edge::{DrawEdge, Drawing, Fills};
use sake_user32_core::framectl::{DrawFrameControl, HILIGHT, Picture};

use crate::syscolor::system_color;
use crate::{User, needs};

/// 関数の表。
pub static APIS: [Api; 2] = [row!(User32, "DrawEdge", step(drawing) DrawEdge), row!(User32, "DrawFrameControl", step(drawing) DrawFrameControl)];

/// DrawEdge と DrawFrameControl の借りる状態。
fn drawing<'a>(ctx: &'a mut Ctx<'_, '_, User>) -> Drawing<'a> {
    let process = ctx.process();
    let (_, _, _, env) = ctx.layers();
    Drawing { guest: Guest::new(env, process) }
}

/// DC `dc` の論理の座標の矩形 `rect` の、装置の座標の範囲。
///
/// # 契約
/// - 拒む: [`sake_gdi32::look::device`] の拒むもの
/// - 後: [`sake_gdi32::look::device`] と同じ @test(sake::guests drawedge::the_default_host_matches_windows)
fn device(ctx: &mut Ctx<'_, '_, User>, api: &'static str, dc: u32, rect: [i32; 4]) -> Result<Area, End> {
    sake_gdi32::look::device(&ctx.on::<Gdi>(), api, dc, rect)
}

impl Carry<User> for Fills {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, User>, keep: Keep<N>) -> Result<Carried<(), N>, End> {
        let mut ops = Vec::with_capacity(self.fills.len());
        for (rect, color) in self.fills {
            ops.push(Op::Fill(device(ctx, keep.api(), self.dc, rect)?, system_color(color)));
        }
        needs::draw_look(ctx, sake_gdi32::Hgdi(self.dc), &ops)?;
        Ok(Carried::Now((), keep))
    }

    fn received(_: Arrived<'_>) -> Result<(), End> {
        Err(state("その場で済む縁を塗る頼みに、済んだ知らせが届いた"))
    }
}

impl Carry<User> for Picture {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, User>, keep: Keep<N>) -> Result<Carried<(), N>, End> {
        let mut ops = Vec::new();
        for (rect, color) in self.fills {
            ops.push(Op::Fill(device(ctx, keep.api(), self.dc, rect)?, system_color(color)));
        }
        if let Some(rect) = self.checker {
            ops.push(Op::Checker(device(ctx, keep.api(), self.dc, rect)?, system_color(HILIGHT)));
        }
        for (rect, color) in self.glyphs {
            ops.push(Op::Fill(device(ctx, keep.api(), self.dc, rect)?, system_color(color)));
        }
        if let Some(stamp) = self.stamp {
            ops.push(Op::Fill(device(ctx, keep.api(), self.dc, stamp.ground)?, Rgb { red: 255, green: 255, blue: 255 }));
            for rect in stamp.ink {
                ops.push(Op::Fill(device(ctx, keep.api(), self.dc, rect)?, Rgb { red: 0, green: 0, blue: 0 }));
            }
        }
        needs::draw_look(ctx, sake_gdi32::Hgdi(self.dc), &ops)?;
        Ok(Carried::Now((), keep))
    }

    fn received(_: Arrived<'_>) -> Result<(), End> {
        Err(state("その場で済む部品の絵を描く頼みに、済んだ知らせが届いた"))
    }
}
