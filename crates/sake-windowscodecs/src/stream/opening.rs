//! 流れの初期化の頼みの運び方。順番は [`sake_windowscodecs_core::stream::laying`]。

use sake::end::End;
use sake::win::ctx::Ctx;
use sake::win::state;
use sake::win::step::{Arrived, Carried, Carry, Keep};
use sake::win::api::unsupported;
use sake_save::Save;
use sake_windowscodecs_core::stream::laying::{Laid, State, Wanted};

use crate::Windowscodecs;
use crate::cases::WindowscodecsCase;
use crate::file::{Purpose, opened};
use crate::flow::{self, Flow, Tap};
use crate::needs;

/// 初期化の方法の行が借りる状態。
pub(super) fn laying<'a>(ctx: &'a mut Ctx<'_, '_, Windowscodecs>) -> State<'a> {
    let (windowscodecs, ..) = ctx.layers();
    State { flows: windowscodecs }
}

/// 流れ `number` を、ほかの流れを持つ `flow` で初期化する。
///
/// # 契約
/// - 拒む: IWICStream でも ole32 の流れでもない `under` は `ForeignStream` で止まる
/// - 後: `under` の見える参照が一つ増え、流れは `flow` @test(sake::guests wicstream::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, &str, u32, u32, Flow) -> Result<(), End>)]
pub(super) fn laid_over(ctx: &mut Ctx<'_, '_, Windowscodecs>, api: &'static str, number: u32, under: u32, flow: Flow) -> Result<(), End> {
    match flow::tap(ctx, api, under)? {
        Tap::Inner(_) => super::super::objects::retain(ctx, api, under).map(|_| ())?,
        Tap::Outer(_) => needs::retain_outer(ctx, api, under)?,
        Tap::Guest(_) => return Err(unsupported(api, WindowscodecsCase::ForeignStream)),
    }
    flow::set_flow(ctx.dll_mut(), number, flow)
}

impl Carry<Windowscodecs> for Wanted {
    fn carry<N: Save + Clone + core::fmt::Debug + 'static>(self, ctx: &mut Ctx<'_, '_, Windowscodecs>, keep: Keep<N>) -> Result<Carried<Laid, N>, End> {
        match self {
            Self::Lay { this, under, flow } => {
                const API: &str = "IWICStream::InitializeFromIStream";
                let number = flow::stream_number(ctx, API, this)?;
                laid_over(ctx, API, number, under, flow)?;
                Ok(Carried::Now(Laid, keep))
            }
            Self::Open { this, name, access } => {
                let number = flow::stream_number(ctx, "IWICStream::InitializeFromFilename", this)?;
                Ok(Carried::Later(opened(ctx, name, access, Purpose::Stream(number))?))
            }
        }
    }

    fn received(_: Arrived<'_>) -> Result<Laid, End> {
        Err(state("流れの初期化は後から届かない"))
    }
}
