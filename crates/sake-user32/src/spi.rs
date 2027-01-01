//! user32 の SystemParametersInfoA と SystemParametersInfoW。処理は [`sake_user32_core::spi`]。

use sake::win::api::Api;
use sake::win::ctx::Ctx;
use sake::win::step::Guest;
use sake_user32_core::spi::rules::BorderForm;
use sake_user32_core::spi::{self as calls, Once, Preparation, View};
pub(crate) use sake_user32_core::spi::{area, structures, work_area};

use crate::User;
use crate::frame::{FrameEra, MetricsOnce};

impl Preparation for MetricsOnce {
    fn called(&self) -> Once {
        MetricsOnce::called(self)
    }

    fn sized(&self) -> Once {
        MetricsOnce::sized(self)
    }

    fn done(&mut self, sized: bool) {
        MetricsOnce::done(self, sized);
    }
}

/// SystemParametersInfo の借りる状態。
pub(crate) fn view<'a>(ctx: &'a mut Ctx<'_, '_, User>) -> View<'a> {
    let (process, screen) = (ctx.process(), ctx.dll().desktop.screen());
    let borders = FrameEra::of(ctx.core().subsystem_version).map(|era| match era {
        FrameEra::Thin => BorderForm::Folded,
        FrameEra::Padded => BorderForm::Separate,
    });
    let (user, _, _, env) = ctx.layers();
    View { once: &mut user.local.metrics, access: &mut user.access, screen, borders, guest: Guest::new(env, process) }
}

/// SystemParametersInfoA と SystemParametersInfoW。
pub static APIS: [Api; 2] = [
    row!(User32, "SystemParametersInfoA", pure(view) calls::system_parameters_info_a, crate::frame::FirstUse::SharesMetrics, loads Metrics),
    row!(User32, "SystemParametersInfoW", pure(view) calls::system_parameters_info_w, crate::frame::FirstUse::SharesMetrics, loads Metrics),
];
