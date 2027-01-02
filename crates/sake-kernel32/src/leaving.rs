//! 呼んだ所を離れる頼み ([`sake_kernel32_core::thread::leaving`]) と、後始末の関数を呼ぶ頼みの運び方。

use core::fmt::Debug;

use kome::ExitCode;
use sake::end::End;
use sake::win::api::unsupported;
use sake::win::ctx::Ctx;
use sake::win::kernel32::fls::called;
use sake::win::kernel32::{Kernel32, needs};
use sake::win::leaf::Requests;
use sake::win::step::{Arrived, Carried, Keep, Port};
use sake::win::{Reply, state};
use sake_kernel32_core::thread::fiber::deleting::Errand;
use sake_kernel32_core::thread::fls::freeing::Clean;
use sake_kernel32_core::thread::leaving::Departure;
use sake_save::Save;

/// 借りる状態の無い関数の触る所。
pub(crate) const fn nothing(_: &mut Ctx<'_, '_, Kernel32>) {}

/// 離れる頼みと後始末の頼みの運び手。
pub(crate) struct Leavings;

impl Port<Kernel32, Departure> for Leavings {
    fn carry<N: Save + Clone + Debug + 'static>(departure: Departure, ctx: &mut Ctx<'_, '_, Kernel32>, requests: &mut Requests<'_, '_>, _: Keep<N>) -> Result<Carried<core::convert::Infallible, N>, End> {
        Ok(Carried::Later(match departure {
            Departure::Thread(code) => needs::end_thread(ctx, requests, code)?,
            Departure::Process(code) => needs::exit_process(ctx, requests, code)?,
            Departure::KillThread(code) => {
                let thread = ctx.thread();
                ctx.env().kernel.terminate_thread(thread, ExitCode::new(u64::from(code)))?;
                Reply::Ended
            }
            Departure::KillProcess(code) => {
                let process = ctx.process();
                ctx.env().kernel.exit_process(process, ExitCode::new(u64::from(code)))?;
                Reply::Ended
            }
            Departure::Fiber(record) => Reply::Fiber(record),
            Departure::Deliver(request) => Reply::Seh(request),
            Departure::Stop { api, case } => return Err(unsupported(api, case)),
        }))
    }

    fn received(_: Arrived<'_>) -> Result<core::convert::Infallible, End> {
        Err(state("離れた所へ答えが届いた"))
    }
}

/// 後始末の関数が戻った。値を返さない関数なので、残った値は幅に関わらず見ない。
const fn cleaned(arrived: &Arrived<'_>) -> Result<(), End> {
    match arrived {
        Arrived::Returned(..) | Arrived::Long(..) => Ok(()),
        Arrived::Woken(_) | Arrived::Whole(_) => Err(state("後始末の関数の戻りでない")),
    }
}

impl Port<Kernel32, Clean> for Leavings {
    fn carry<N: Save + Clone + Debug + 'static>(clean: Clean, _: &mut Ctx<'_, '_, Kernel32>, _: &mut Requests<'_, '_>, keep: Keep<N>) -> Result<Carried<(), N>, End> {
        Ok(Carried::Later(called(clean, keep.then())))
    }

    fn received(arrived: Arrived<'_>) -> Result<(), End> {
        cleaned(&arrived)
    }
}

impl Port<Kernel32, Errand> for Leavings {
    fn carry<N: Save + Clone + Debug + 'static>(errand: Errand, ctx: &mut Ctx<'_, '_, Kernel32>, requests: &mut Requests<'_, '_>, keep: Keep<N>) -> Result<Carried<(), N>, End> {
        Ok(Carried::Later(match errand {
            Errand::Clean(clean) => called(clean, keep.then()),
            Errand::EndThread(code) => needs::end_thread(ctx, requests, code)?,
        }))
    }

    fn received(arrived: Arrived<'_>) -> Result<(), End> {
        cleaned(&arrived)
    }
}
