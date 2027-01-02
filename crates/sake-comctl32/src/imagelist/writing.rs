//! ImageList_Write の頼みの運び方。手続きの扱いは [`sake_comctl32_core::imagelist::writing`] が持つ。

use core::fmt::Debug;

use sake::end::End;
use sake::win::ctx::Ctx;
use sake::win::step::{Arrived, Carried, Carry, Keep};
use sake_comctl32_core::imagelist::writing::{Read, Request, Told};
use sake_save::Save;

use crate::{Comctl32, needs};

/// 関数の名前。
const WRITE: &str = "ImageList_Write";

impl Carry<Comctl32> for Request {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, Comctl32>, keep: Keep<N>) -> Result<Carried<Told, N>, End> {
        match self {
            Self::Write(invoke) => match invoke.carry(ctx, keep)? {
                Carried::Later(reply) => Ok(Carried::Later(reply)),
                Carried::Now(..) => Err(sake::win::state("ゲストの関数を呼ぶ頼みがその場で済んだ")),
            },
            Self::Strip { bitmap, size: (width, height) } => {
                let area = [0, 0, width.cast_signed(), height.cast_signed()];
                let pixels = needs::strip_pixels(ctx, WRITE, bitmap, area)?;
                let palette = needs::strip_palette(ctx, WRITE, bitmap)?;
                Ok(Carried::Now(Told::Strip(Read { palette, pixels }), keep))
            }
        }
    }

    fn received(arrived: Arrived<'_>) -> Result<Told, End> {
        needs::invoked(arrived).map(Told::Returned)
    }
}
