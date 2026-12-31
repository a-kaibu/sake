//! 名前の問い合わせの頼みの運び方。順番は [`sake_windowscodecs_core::metadata::query`]。

use sake::end::End;
use sake::win::ctx::Ctx;
use sake::win::state;
use sake::win::step::{Arrived, Carried, Carry, Guest, Keep};
use sake::win::companions::Deed;
use sake_save::Save;
use sake_windowscodecs_core::metadata::query::{State, Supplied, Wanted};

use super::{MetaReader, placed, stirred};
use crate::Windowscodecs;
use crate::loads;
use crate::needs;
use sake::win::Reply;
use sake::win::callback::Callback;
use super::demanding::{Met, delivered, met};
use crate::objects::{Face, Halt, Object, carried, made, retain, shown};

/// 呼んだ方法の名前。
const API: &str = "IWICMetadataQueryReader::GetMetadataByName";

/// 問い合わせの行が借りる状態。
pub(super) fn querying<'a>(ctx: &'a mut Ctx<'_, '_, Windowscodecs>) -> State<'a> {
    let process = ctx.process();
    let ansi = needs::narrowing(ctx);
    let (windowscodecs, _, _, env) = ctx.layers();
    State { objects: &mut windowscodecs.objects, ansi, guest: Guest::new(env, process) }
}

/// 塊の新しい読み手を作り、その IUnknown のポインタを返す。
fn inner(ctx: &mut Ctx<'_, '_, Windowscodecs>, reader: MetaReader) -> Result<u32, End> {
    retain(ctx, API, reader.source.owner)?;
    let addr = made(ctx, Object::Reader(reader))?;
    shown(ctx, addr, Face::Unknown)
}

fn supplied(ctx: &mut Ctx<'_, '_, Windowscodecs>, wanted: Wanted) -> Result<Supplied, Halt> {
    Ok(match wanted {
        Wanted::Stir { source, stir } => {
            stirred(ctx, API, &source, stir)?;
            Supplied::Stirred
        }
        Wanted::Place(bytes) => Supplied::Placed(placed(ctx, &bytes)?),
        Wanted::LoadReader { xmp } => {
            loads::reader(ctx, xmp)?;
            Supplied::Loaded
        }
        Wanted::Inner(reader) => Supplied::Made(inner(ctx, reader)?),
        Wanted::Automation => {
            loads::automation(ctx, Deed::ImagingBlock)?;
            Supplied::Loaded
        }
        Wanted::Photo => {
            loads::photo(ctx)?;
            Supplied::Loaded
        }
        Wanted::Fetch(_) => return Err(state("塊を読む頼みは呼び出しになる").into()),
    })
}

impl Carry<Windowscodecs> for Wanted {
    fn carry<N: Save + Clone + core::fmt::Debug + 'static>(self, ctx: &mut Ctx<'_, '_, Windowscodecs>, keep: Keep<N>) -> Result<Carried<Supplied, N>, End> {
        match self {
            Wanted::Fetch(demand) => match met(ctx, demand) {
                Ok(Met::Now(delivered)) => Ok(Carried::Now(Supplied::Fetched(delivered), keep)),
                Ok(Met::Call { target, args }) => Ok(Carried::Later(Reply::Call(Callback { target, args, then: keep.then() }))),
                Err(halt) => carried(Err(halt), keep),
            },
            wanted @ (Wanted::Stir { .. } | Wanted::Place(_) | Wanted::LoadReader { .. } | Wanted::Inner(_) | Wanted::Automation | Wanted::Photo) => carried(supplied(ctx, wanted), keep),
        }
    }

    fn received(arrived: Arrived<'_>) -> Result<Supplied, End> {
        Ok(Supplied::Fetched(delivered(arrived)?))
    }
}
