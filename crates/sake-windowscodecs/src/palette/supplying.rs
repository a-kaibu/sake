//! 絵からのパレット作成の頼みを運ぶ。

use sake::end::End;
use sake::guest::host_len;
use sake::win::Reply;
use sake::win::ctx::Ctx;
use sake::win::state;
use sake::win::step::{Arrived, Carried, Carry, Keep};
use sake_image::Palette;
use sake_save::Save;
use sake_windowscodecs_core::palette::sampling::{Sample, Supplied, Wanted};

use super::sampled;
use crate::Windowscodecs;
use crate::foreign;
use crate::loads::{self, inked};
use crate::objects::{Halt, settled};

/// 源の色を採る。CMYK の源は先に最後のエラーを [`inked`] にする。
fn colors(ctx: &mut Ctx<'_, '_, Windowscodecs>, api: &'static str, sample: Sample, cmyk: bool) -> Result<Palette, Halt> {
    if cmyk {
        inked(ctx)?;
    }
    let palette = sampled(ctx, api, sample.source, host_len(sample.count), sample.transparent)?;
    loads::bitmap(ctx)?;
    Ok(palette)
}

impl Carry<Windowscodecs> for Wanted {
    fn carry<N: Save + Clone + core::fmt::Debug + 'static>(self, ctx: &mut Ctx<'_, '_, Windowscodecs>, keep: Keep<N>) -> Result<Carried<Supplied, N>, End> {
        match self {
            Self::Guest { this, sample } => {
                let Sample { source, count, transparent } = sample;
                let start = foreign::sample::Start { this, source, count, transparent, converting: None };
                match foreign::sample::start(ctx, start) {
                    Ok(reply) => Ok(Carried::Later(reply)),
                    Err(halt) => Ok(Carried::Later(settled(Err(halt))?)),
                }
            }
            Self::Colors { sample, inked: cmyk } => {
                let supplied = match colors(ctx, keep.api(), sample, cmyk) {
                    Ok(palette) => Ok(palette),
                    Err(Halt::End(end)) => return Err(end),
                    Err(Halt::Answer(Reply::Return(refused))) => Err(refused),
                    Err(Halt::Answer(_)) => return Err(state("色を採る読みがゲストを呼んだ")),
                };
                Ok(Carried::Now(Supplied::Colors(supplied), keep))
            }
        }
    }

    fn received(_: Arrived<'_>) -> Result<Supplied, End> {
        Err(state("絵からのパレット作成の頼みは後から届かない"))
    }
}
