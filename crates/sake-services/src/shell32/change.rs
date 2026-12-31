//! SHChangeNotify。処理は [`sake_shell32_core::change`]。

use sake::win::api::{Api, api};
use sake::win::ctx::Ctx;
use sake::win::step::Guest;
use sake_shell32_core::change::{Notifier, sh_change_notify};

use super::Shell32;

pub(super) static APIS: [Api; 1] = [api!(Shell32, "SHChangeNotify", pure(notifier) sh_change_notify)];

/// 知らせの関数の借りる状態。
fn notifier<'a>(ctx: &'a mut Ctx<'_, '_, Shell32>) -> Notifier<'a> {
    let process = ctx.process();
    let (shell, _, _, env) = ctx.layers();
    Notifier { namespace: &mut shell.known.namespace, guest: Guest::new(env, process) }
}
