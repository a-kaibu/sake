//! 書体の実体の輪郭 (IDWriteFontFace::GetGlyphRunOutline): 字の並びの輪郭を、ゲストの IDWriteGeometrySink を呼んで渡す。
//!
//! 点の計算は `sake_dwrite_core::outline`。ここはゲストの引数を読み、受け手を呼ぶ。


use core::fmt::Debug;

use super::Dwrite;
use super::api::works;
use sake::end::End;
use sake::guest::le_bytes;
use sake::win::args::ComObject;
use sake::win::callback::Arg;
use sake::win::ctx::Ctx;
use sake::win::ole32::com::S_OK;
use sake::win::series::{Method, methods};
use sake::win::state;
use sake::win::step::{Arrived, Carried, Carry, Keep};
use sake_dwrite_core::outline::calls::Told;
use sake_dwrite_core::outline::{Point, Stroke};
use sake_save::Save;

/// 受け手 `sink` の、輪郭の線 `stroke` を渡す方法の呼び出し。
///
/// # 契約
/// - 後: 塗り方・図形の始め・直線・曲線・図形の終わりの方法。点は中身で渡す @test(sake::guests dwoutline::the_default_host_matches_windows)
fn told(sink: u32, stroke: &Stroke) -> Method {
    let points = |points: &[Point]| Arg::Block(le_bytes(&points.concat()));
    let (slot, args) = match stroke {
        Stroke::Fill => (3, vec![Arg::Value(1)]),
        Stroke::Begin([x, y]) => (5, vec![Arg::Value(*x), Arg::Value(*y), Arg::Value(0)]),
        Stroke::Line(point) => (6, vec![points(&[*point]), Arg::Value(1)]),
        Stroke::Curve(curve) => (7, vec![points(curve), Arg::Value(1)]),
        Stroke::End => (8, vec![Arg::Value(1)]),
    };
    Method::new(ComObject(sink), slot, args)
}

impl Carry<Dwrite> for Told {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, Dwrite>, _: Keep<N>) -> Result<Carried<(), N>, End> {
        works(ctx, Self::WORK)?;
        methods(ctx, self.strokes.iter().map(|stroke| told(self.sink, stroke)).collect(), S_OK).map(Carried::Later)
    }

    fn received(_: Arrived<'_>) -> Result<(), End> {
        Err(state("輪郭を渡す呼び出しの列は戻りを続きに届けない"))
    }
}
