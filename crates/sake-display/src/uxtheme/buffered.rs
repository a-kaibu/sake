//! 描画のバッファの関数の表と、バッファを gdi32 に作る・写す・消す頼みの運び方。

use core::fmt::Debug;
use core::marker::PhantomData;

use sake::end::End;
use sake::guest::Va;
use sake::win::api::{Api, Widths, api};
use sake::win::ctx::Ctx;
use sake::win::state;
use sake::win::step::{Arrived, Carried, Carry, Keep};
use sake_gdi32::buffer::Buffer;
use sake_gdi32::surface::Layout;
use sake_save::Save;
use sake_uxtheme_core::buffered::calls::{Begin, End as EndPaint, Finish, Open, Paints, init, un_init};
use sake_uxtheme_core::buffered::queries::{clear, get_bits, get_dc, get_target_dc, get_target_rect, set_alpha};
use sake_uxtheme_core::buffered::paints::Surface;
use sake_winapi::guest::Guest;

use crate::uxtheme::{Uxtheme, needs};

/// gdi32 に作ったバッファ。
#[derive(Debug, Save)]
pub(super) struct Held(Buffer);

impl Surface for Held {
    fn dc(&self) -> u32 {
        self.0.dc()
    }

    fn bits(&self) -> Va {
        self.0.bits()
    }

    fn layout(&self) -> Layout {
        self.0.layout()
    }
}

/// 描画のバッファの関数。
pub static APIS: [Api; 10] = [
    Api { widths: Widths::Narrow, ..api!(Uxtheme, "BeginBufferedPaint", step(paints) Begin<Held>) },
    Api { widths: Widths::Narrow, ..api!(Uxtheme, "EndBufferedPaint", step(paints) EndPaint<Held>) },
    api!(Uxtheme, "BufferedPaintInit", narrow pure(paints) init::<Held>),
    api!(Uxtheme, "BufferedPaintUnInit", narrow pure(paints) un_init::<Held>),
    api!(Uxtheme, "GetBufferedPaintDC", narrow pure(paints) get_dc::<Held>),
    api!(Uxtheme, "GetBufferedPaintTargetDC", narrow pure(paints) get_target_dc::<Held>),
    api!(Uxtheme, "GetBufferedPaintTargetRect", narrow pure(paints) get_target_rect::<Held>),
    api!(Uxtheme, "GetBufferedPaintBits", narrow pure(paints) get_bits::<Held>),
    api!(Uxtheme, "BufferedPaintClear", narrow pure(paints) clear::<Held>),
    api!(Uxtheme, "BufferedPaintSetAlpha", narrow pure(paints) set_alpha::<Held>),
];

/// 描画のバッファの関数の借りるもの。
fn paints<'a>(ctx: &'a mut Ctx<'_, '_, Uxtheme>) -> Paints<'a, Held> {
    let process = ctx.process();
    let (uxtheme, _, env) = ctx.parts();
    Paints { guest: Guest::new(env, process), themes: &mut uxtheme.themes, buffered: &mut uxtheme.buffered }
}

impl Carry<Uxtheme> for Open<Held> {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, Uxtheme>, keep: Keep<N>) -> Result<Carried<Option<Held>, N>, End> {
        let Self(wanted, PhantomData) = self;
        let held = if needs::is_dc(ctx, wanted.target) { Some(Held(needs::open_buffer(ctx, "BeginBufferedPaint", wanted)?)) } else { None };
        Ok(Carried::Now(held, keep))
    }

    fn received(_: Arrived<'_>) -> Result<Option<Held>, End> {
        Err(state("その場で済む頼みに、戻りが届いた"))
    }
}

impl Carry<Uxtheme> for Finish {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, Uxtheme>, keep: Keep<N>) -> Result<Carried<(), N>, End> {
        const API: &str = "EndBufferedPaint";
        match self {
            Self::Show { paint, area } => needs::show_buffer(ctx, API, paint, area)?,
            Self::Close(paint) => needs::close_buffer(ctx, paint)?,
        }
        Ok(Carried::Now((), keep))
    }

    fn received(_: Arrived<'_>) -> Result<(), End> {
        Err(state("その場で済む頼みに、戻りが届いた"))
    }
}

impl Held {
    /// 中のバッファ。
    pub(super) const fn buffer(&self) -> &Buffer {
        &self.0
    }

    /// 中のバッファを渡す。
    pub(super) const fn into_buffer(self) -> Buffer {
        self.0
    }
}
