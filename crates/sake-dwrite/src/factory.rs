//! IDWriteFactory から IDWriteFactory3 の、[`sake_dwrite_core::factory::makers`] に貸すもの。

use super::api::{created, works};
use super::first::Work;
use super::held::{factory_mut, referenced};
use super::object::{Face, Kind};
use super::{Dwrite, needs};
use sake::end::End;
use sake::win::args::ComObject;
use sake::win::ctx::Ctx;
use sake::win::state;
use sake::win::step::{Arrived, Carried, Carry, Guest, Keep};
use sake_dwrite_core::factory::makers::{Makers, Table, Wanted};
use sake_dwrite_core::locales::names::Found;
use sake_save::Save;
use core::fmt::Debug;

/// 工場の方法に貸すオブジェクトの表と呼び出し元のメモリ。
pub(super) fn makers<'a>(ctx: &'a mut Ctx<'_, '_, Dwrite>) -> Makers<'a> {
    let process = ctx.process();
    let (dwrite, _, _, env) = ctx.layers();
    Makers { table: dwrite, primary: sake_user32::monitors::PRIMARY, guest: Guest::new(env, process) }
}

impl Table for Dwrite {
    fn is_factory(&self, this: ComObject) -> bool {
        matches!(self.objects.kind_ref(this.0), Some(Kind::Factory(_)))
    }

    fn find_name(&mut self, name: &[u16]) -> Found {
        self.names.find(name, needs::is_installed_locale)
    }
}

/// 工場 `factory` の GDI との行き来に参照を一つ足して返す。無ければ作る。
fn interop_of(ctx: &mut Ctx<'_, '_, Dwrite>, factory: u32) -> Result<u32, End> {
    const API: &str = "IDWriteFactory::GetGdiInterop";
    if let Some(interop) = factory_mut(ctx, API, factory)?.interop {
        referenced(ctx, API, interop)?;
        return Ok(interop);
    }
    referenced(ctx, API, factory)?;
    let interop = created(ctx, Face::Main, Kind::Interop { factory })?;
    factory_mut(ctx, API, factory)?.interop = Some(interop);
    Ok(interop)
}

impl Carry<Dwrite> for Wanted {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, Dwrite>, keep: Keep<N>) -> Result<Carried<u32, N>, End> {
        let address = match self {
            Self::Params(work, params) => {
                works(ctx, work)?;
                created(ctx, Face::Main, Kind::Params(params))?
            }
            Self::Substitution(digits) => created(ctx, Face::Main, Kind::Substitution(digits))?,
            Self::Analyzer => created(ctx, Face::Main, Kind::Analyzer)?,
            Self::Fallback(ComObject(factory)) => {
                works(ctx, Work::Fallback)?;
                referenced(ctx, "IDWriteFactory::GetSystemFontFallback", factory)?;
                created(ctx, Face::Main, Kind::Fallback { factory })?
            }
            Self::Interop(ComObject(factory)) => interop_of(ctx, factory)?,
            Self::Thrown(error) => {
                if let Some(error) = error {
                    ctx.set_last_error(error)?;
                }
                works(ctx, Work::Throw)?;
                0
            }
        };
        Ok(Carried::Now(address, keep))
    }

    fn received(_: Arrived<'_>) -> Result<u32, End> {
        Err(state("工場の頼みは後から届かない"))
    }
}
