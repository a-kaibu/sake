//! DrawText と DrawTextLayout の頼みの運び方と、DirectWrite に渡す描き手。処理は `sake_d2d1_core::layouts`。

use sake::end::End;
use sake::win::api::Dll;
use sake::win::args::ComObject;
use sake::win::ctx::Ctx;
use sake::win::step::{Arrived, Carried, Carry, Keep};
use sake_d2d1_core::layouts::Laying;
use sake_save::Save;
use sake_winapi::invoke::{Invoke, Returned};

use super::D2d1;
use super::object::{Object, create, release};

/// 描き手を作る方法の名前。
const API: &str = "ID2D1RenderTarget::DrawTextLayout";

/// 描き手の持つもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(super) struct Painter {
    /// 描画先。
    pub(super) target: u32,
    /// ブラシ。
    pub(super) brush: u32,
    /// 画素に揃えないか。
    pub(super) unsnapped: bool,
}

/// 値だけを返す答え。
const fn word(value: u32) -> Returned {
    Returned { value, blocks: Vec::new() }
}

impl Carry<D2d1> for Laying {
    fn carry<N: Save + Clone + core::fmt::Debug + 'static>(self, ctx: &mut Ctx<'_, '_, D2d1>, keep: Keep<N>) -> Result<Carried<Returned, N>, End> {
        match self {
            Laying::Call(invoke) => invoke.carry(ctx, keep),
            Laying::CreateFactory(args) => {
                let target = ctx.function_address(Dll::Dwrite, "DWriteCreateFactory")?;
                Invoke { target, args }.carry(ctx, keep)
            }
            Laying::Renderer { target, brush, unsnapped } => {
                let renderer = create(ctx, API, Object::Renderer(Painter { target, brush, unsnapped }))?;
                Ok(Carried::Now(word(renderer), keep))
            }
            Laying::Drop(renderer) => {
                release(ctx, (ComObject(renderer),))?;
                Ok(Carried::Now(word(0), keep))
            }
        }
    }

    fn received(arrived: Arrived<'_>) -> Result<Returned, End> {
        <Invoke as Carry<D2d1>>::received(arrived)
    }
}
