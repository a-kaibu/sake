//! 変換器の初期化の頼みを運ぶ。

use sake::end::End;
use sake::win::Reply;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::state;
use sake::win::step::{Arrived, Carried, Carry, Keep};
use sake_save::Save;
use sake_windowscodecs_core::converting::initializing::{Supplied, Wanted};

use super::choice::prepared;
use crate::Windowscodecs;
use crate::foreign;
use crate::objects::{Halt, drop_reference, made, settled};

impl Carry<Windowscodecs> for Wanted {
    fn carry<N: Save + Clone + core::fmt::Debug + 'static>(self, ctx: &mut Ctx<'_, '_, Windowscodecs>, keep: Keep<N>) -> Result<Carried<Supplied, N>, End> {
        let api = keep.api();
        match self {
            Self::Guest { this, under, format, asked } => match foreign::convert::start(ctx, this, under, format, asked) {
                Ok(reply) => Ok(Carried::Later(reply)),
                Err(halt) => Ok(Carried::Later(settled(Err(halt))?)),
            },
            Self::Greet => {
                if ctx.dll().greeted {
                    ctx.set_last_error(WinError::SUCCESS)?;
                }
                Ok(Carried::Now(Supplied::Done, keep))
            }
            Self::Object(object) => Ok(Carried::Now(Supplied::Made(made(ctx, *object)?), keep)),
            Self::Prepare { under, format, asked, clear } => {
                let supplied = match prepared(ctx, api, under, format, (asked, clear)) {
                    Ok(ready) => Ok(Box::new(ready)),
                    Err(Halt::End(end)) => return Err(end),
                    Err(Halt::Answer(Reply::Return(refused))) => Err(refused),
                    Err(Halt::Answer(_)) => return Err(state("変換の用意がゲストを呼んだ")),
                };
                Ok(Carried::Now(Supplied::Prepared(supplied), keep))
            }
            Self::Drop(this) => {
                drop_reference(ctx, api, this)?;
                Ok(Carried::Now(Supplied::Done, keep))
            }
        }
    }

    fn received(_: Arrived<'_>) -> Result<Supplied, End> {
        Err(state("変換器の初期化の頼みは後から届かない"))
    }
}
