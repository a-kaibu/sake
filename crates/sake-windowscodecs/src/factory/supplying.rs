//! 工場が源から作る方法の頼みを運ぶ。

use sake::end::End;
use sake::guest::Va;
use sake::win::ctx::Ctx;
use sake::win::state;
use sake::win::step::{Arrived, Carried, Carry, Keep};
use sake_save::Save;
use sake_windowscodecs_core::factory::sources::{Part, Supplied, Wanted};

use crate::Windowscodecs;
use crate::bitmap;
use crate::decoder;
use crate::file::{self, Purpose};
use crate::foreign::create;
use sake_windowscodecs_core::making;
use crate::objects::{carried, made, replied, settled};

impl Carry<Windowscodecs> for Wanted {
    fn carry<N: Save + Clone + core::fmt::Debug + 'static>(self, ctx: &mut Ctx<'_, '_, Windowscodecs>, keep: Keep<N>) -> Result<Carried<Supplied, N>, End> {
        let api = keep.api();
        match self {
            Self::Guest { under, out, part } => {
                let part = match part {
                    Part::Whole(option) => making::Part::Whole(option),
                    Part::Cut { x, y, width, height } => making::Part::Cut { x, y, width, height },
                };
                let started = create::start(ctx, under, Va::new(out), part);
                Ok(Carried::Later(replied(started)?))
            }
            Self::Copy { under, rect } => {
                let copied = bitmap::copied(ctx, api, under, rect).map(|copy| Supplied::Copied(Box::new(copy)));
                carried(copied, keep)
            }
            Self::Carried { under } => {
                let palette = bitmap::carried(ctx, api, under).map(Supplied::Carried);
                carried(palette, keep)
            }
            Self::Object(object) => Ok(Carried::Now(Supplied::Made(made(ctx, *object)?), keep)),
            Self::Stream { stream, out, on_load } => match decoder::from_stream(ctx, api, stream, Va::new(out), on_load) {
                Ok(reply) => Ok(Carried::Later(reply)),
                refused => Ok(Carried::Later(settled(refused.map(|_| ()))?)),
            },
            Self::Open { name, access, out, on_load } => {
                let purpose = if on_load { Purpose::Loaded(Va::new(out)) } else { Purpose::Decoder(Va::new(out)) };
                Ok(Carried::Later(file::opened(ctx, Va::new(name), access, purpose)?))
            }
        }
    }

    fn received(_: Arrived<'_>) -> Result<Supplied, End> {
        Err(state("工場が源から作る頼みは後から届かない"))
    }
}
