//! IWICBitmapDecoder::GetFrameCount と GetFrame の頼みを運ぶ。

use sake::end::End;
use sake::guest::{Va, host_len};
use sake::win::ctx::Ctx;
use sake::win::step::{Arrived, Carried, Carry, Keep};
use sake::win::state;
use sake_save::Save;
use sake_windowscodecs_core::decoder::frames::{Goal, Supplied, Wanted};
use sake_windowscodecs_core::object::Face;

use crate::Windowscodecs;
use crate::incoming::copy;
use crate::objects::{carried, shown};

impl Carry<Windowscodecs> for Wanted {
    fn carry<N: Save + Clone + core::fmt::Debug + 'static>(self, ctx: &mut Ctx<'_, '_, Windowscodecs>, keep: Keep<N>) -> Result<Carried<Supplied, N>, End> {
        match self {
            Self::Animate { this, goal, out } => Ok(Carried::Later(match goal {
                Goal::Count => copy::counted(ctx, this, Va::new(out))?,
                Goal::Frame(number) => copy::chosen(ctx, this, number, Va::new(out))?,
            })),
            Self::Scan { this, upto, counts } => {
                let scanned = crate::frame::scanned(ctx, keep.api(), this, host_len(upto), counts).map(|()| Supplied::Done);
                carried(scanned, keep)
            }
            Self::Shown { this, number } => Ok(Carried::Now(Supplied::Shown(shown(ctx, this, Face::Frame(number))?), keep)),
        }
    }

    fn received(_: Arrived<'_>) -> Result<Supplied, End> {
        Err(state("絵の数と絵の頼みは後から届かない"))
    }
}
