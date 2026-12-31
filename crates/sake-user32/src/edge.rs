//! 縁を描く DrawEdge。処理と塗る矩形の計算は [`sake_user32_core::edge`]。ここは DC に塗る。

use core::fmt::Debug;

use sake::end::End;
use sake::win::api::Api;
use sake::win::ctx::Ctx;
use sake::win::state;
use sake::win::step::{Arrived, Carried, Carry, Guest, Keep};
use sake_gdi32::Gdi;
use sake_gdi32::look::Op;
use sake_gdi32::surface::Area;
use sake_save::Save;
use sake_user32_core::edge::{DrawEdge, Drawing, Fills};

use crate::syscolor::system_color;
use crate::{User, needs};

/// 関数の表。
pub static APIS: [Api; 1] = [row!(User32, "DrawEdge", step(drawing) DrawEdge)];

/// DrawEdge の借りる状態。
fn drawing<'a>(ctx: &'a mut Ctx<'_, '_, User>) -> Drawing<'a> {
    let process = ctx.process();
    let (_, _, _, env) = ctx.layers();
    Drawing { guest: Guest::new(env, process) }
}

impl Carry<User> for Fills {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, User>, keep: Keep<N>) -> Result<Carried<(), N>, End> {
        let mut ops = Vec::with_capacity(self.fills.len());
        for (rect, color) in self.fills {
            let area: Area = sake_gdi32::look::device(&ctx.on::<Gdi>(), keep.api(), self.dc, rect)?;
            ops.push(Op::Fill(area, system_color(color)));
        }
        needs::draw_look(ctx, sake_gdi32::Hgdi(self.dc), &ops)?;
        Ok(Carried::Now((), keep))
    }

    fn received(_: Arrived<'_>) -> Result<(), End> {
        Err(state("その場で済む縁を塗る頼みに、済んだ知らせが届いた"))
    }
}
