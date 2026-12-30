//! avrt (音などの時間を守る仕事のスレッドの優先度) の関数と、その状態。

use sake::end::End;
use sake::win::api::{Api, api};
use sake::win::ctx::Ctx;
use sake::win::kernel32::needs::id_of;
use sake::win::state;
use sake::win::step::{Arrived, Carried, Carry, Guest, Keep};
use sake_media_core::avrt::{GiveBack, Lend, Mmcss, RevertCharacteristics, SetCharacteristics, Tasks};
use sake_save::Save;

/// avrt の状態 (プロセスごと。`sake_windows::leaves` が持つ)。
#[derive(Debug, Default, Save)]
pub struct Avrt {
    /// 仕事の組と、組に入ったスレッド。
    tasks: Tasks,
}

sake::win::leaf::leaf!(Avrt, Avrt);

/// この DLL の関数の表。src/avrt/ の下の `static APIS` を全て並べる。
static TABLES: &[&[sake::win::api::Api]] = &[
    &APIS,
];

impl sake::win::ctx::SetsLastError for Avrt {}

/// 仕事の関数。
pub static APIS: [Api; 2] = [
    api!(Avrt, "AvSetMmThreadCharacteristicsA", step(mmcss) SetCharacteristics),
    api!(Avrt, "AvRevertMmThreadCharacteristics", step(mmcss) RevertCharacteristics),
];

/// 仕事の関数の借りる状態。
fn mmcss<'a>(ctx: &'a mut Ctx<'_, '_, Avrt>) -> Mmcss<'a> {
    let process = ctx.process();
    let thread = ctx.thread();
    let thread = id_of(ctx, thread).ok();
    let (avrt, core, env) = ctx.parts();
    let running = avrt.tasks.threads().filter(|&id| core.thread_runs(id)).collect();
    Mmcss { guest: Guest::new(env, process), tasks: &mut avrt.tasks, thread, running }
}

impl Carry<Avrt> for Lend {
    fn carry<N: Save + Clone + core::fmt::Debug + 'static>(self, ctx: &mut Ctx<'_, '_, Avrt>, keep: Keep<N>) -> Result<Carried<(), N>, End> {
        ctx.parts().1.lend_priority(self.thread, self.priority)?;
        Ok(Carried::Now((), keep))
    }

    fn received(_: Arrived<'_>) -> Result<(), End> {
        Err(state("スレッドの優先度はその場で変える"))
    }
}

impl Carry<Avrt> for GiveBack {
    fn carry<N: Save + Clone + core::fmt::Debug + 'static>(self, ctx: &mut Ctx<'_, '_, Avrt>, keep: Keep<N>) -> Result<Carried<(), N>, End> {
        ctx.parts().1.return_priority(self.thread)?;
        Ok(Carried::Now((), keep))
    }

    fn received(_: Arrived<'_>) -> Result<(), End> {
        Err(state("スレッドの優先度はその場で戻す"))
    }
}
