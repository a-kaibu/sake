//! 物を作る頼みを果たす。

use sake::end::{End, or_limit};
use sake::win::api::unsupported;
use sake::win::ctx::Ctx;
use sake::win::step::{Arrived, Carried, Carry, Keep};
use sake_quartz_core::cases::QuartzCase;
use sake_quartz_core::graph::{Face, Lamp};
use sake_quartz_core::making::{Made, Make};
use sake_save::Save;

use super::{Quartz, events, graph, needs};

/// ゲストのイベント `noticed` と、それを立てるタイマを持つ。
fn attach(ctx: &mut Ctx<'_, '_, Quartz>, noticed: u32) -> Result<Lamp, End> {
    let object = ctx.core().event(noticed).ok_or(unsupported("MusicGraphOn", QuartzCase::NotAnEvent))?;
    let process = ctx.core().process;
    let timer = or_limit(ctx.env().kernel.create_timer(process, object))?.map_err(End::Limit)?;
    or_limit(ctx.env().kernel.retain_object(process, object))?.map_err(End::Limit)?;
    Ok(Lamp { object, timer })
}

/// 頼み `make` を果たして、作ったものを返す。
fn perform(ctx: &mut Ctx<'_, '_, Quartz>, make: Make) -> Result<Made, End> {
    match make {
        Make::Graph => Ok(Made::Address(ctx.com_object(graph::interface(Face::Builder))?)),
        Make::Attach(noticed) => Ok(Made::Lamp(attach(ctx, noticed.0)?)),
        Make::Notifier => {
            let (thread, wake) = needs::spawn_notifier(ctx)?;
            Ok(Made::Notifier(thread, wake))
        }
        Make::Do(effect) => {
            events::perform(ctx, effect)?;
            Ok(Made::Nothing)
        }
    }
}

impl Carry<Quartz> for Make {
    fn carry<N: Save + Clone + core::fmt::Debug + 'static>(self, ctx: &mut Ctx<'_, '_, Quartz>, keep: Keep<N>) -> Result<Carried<Made, N>, End> {
        Ok(Carried::Now(perform(ctx, self)?, keep))
    }

    fn received(_: Arrived<'_>) -> Result<Made, End> {
        Err(sake::win::state("quartz の作る頼みは待たない"))
    }
}
