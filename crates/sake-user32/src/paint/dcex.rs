//! `GetDCEx` の頼みを運ぶ (判断は [`sake_user32_core::getdcex`])。

use core::fmt::Debug;

use sake::end::End;
use sake::win::ctx::Ctx;
use sake::win::state;
use sake_gdi32::Hgdi;
use sake_save::Save;
use sake_user32_core::getdcex::{Cutter, Cutted, Cutting, Extent, Layer};
use sake::win::step::{Arrived, Carried, Carry, Keep};

use super::{DcKind, WindowDc};
use crate::{User, needs};

/// GetDCEx の借りる状態。
pub(crate) fn cutting<'a>(ctx: &'a mut Ctx<'_, '_, User>) -> Cutting<'a> {
    let (thread, user) = (ctx.thread(), ctx.dll());
    Cutting { windows: &user.windows, kept: user, thread }
}

impl Carry<User> for Cutter {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, User>, keep: Keep<N>) -> Result<Carried<Cutted, N>, End> {
        let reply = match self {
            Cutter::Screen => Cutted::Dc(needs::screen_dc(ctx)?.0),
            Cutter::SameProcess { owner } => {
                crate::across::same_process(ctx, "GetDCEx", owner)?;
                Cutted::Checked
            }
            Cutter::Frame { hwnd, window } => Cutted::Frame(if needs::surfaces(ctx).1.frame(hwnd, window) { Layer::Held } else { Layer::Refused }),
            Cutter::CutRegion { region } => Cutted::Region(match ctx.under_mut().get(Hgdi(region.0)) {
                Some(sake_gdi32::Object::Region(held)) => Some(held.points().clone()),
                Some(_) | None => None,
            }),
            Cutter::Make { hwnd, extent, system, discard } => {
                if let Some(region) = discard {
                    needs::discard_region(ctx, Hgdi(region.0));
                }
                let dc = match extent {
                    Extent::Client => needs::window_dc(ctx, hwnd, system)?,
                    Extent::Whole => ctx.under_mut().whole_dc(hwnd, system).ok_or(End::Limit(kome::Resource::Objects))?,
                };
                ctx.dll_mut().dcs.give(dc, WindowDc { hwnd, kind: DcKind::Get });
                Cutted::Dc(dc.0)
            }
        };
        Ok(Carried::Now(reply, keep))
    }

    fn received(_: Arrived<'_>) -> Result<Cutted, End> {
        Err(state("GetDCEx に届く知らせは無い"))
    }
}
