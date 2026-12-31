//! W のクラスの照会 (GetClassInfoW と GetClassInfoExW) の借りる状態と、DLL の持つクラスの名前の尋ね。

use core::fmt::Debug;

use sake::end::End;
use sake::win::ctx::Ctx;
use sake::win::state;
use sake::win::step::{Arrived, Carried, Carry, Guest, Keep};
use sake_save::Save;
use sake_user32_core::classes::query::{Owned, View};

use crate::derived::class::Known;
use crate::{User, richedit, sysclass};

/// 照会の関数の借りる状態。
pub(crate) fn class_info<'a>(ctx: &'a mut Ctx<'_, '_, User>) -> View<'a> {
    let process = ctx.process();
    let image_base = ctx.core().image_base;
    let (user, _, _, env) = ctx.layers();
    View { classes: &user.local.classes, extras: &user.local.class_bytes, image_base, guest: Guest::new(env, process) }
}

impl Carry<User> for Owned {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, User>, keep: Keep<N>) -> Result<Carried<bool, N>, End> {
        let api = keep.api();
        let owned = Known::named(&self.key).is_some()
            || richedit::present(ctx, &self.key).is_some()
            || sysclass::fields(ctx, api, &self.key, self.instance, self.name)?.is_some();
        Ok(Carried::Now(owned, keep))
    }

    fn received(_: Arrived<'_>) -> Result<bool, End> {
        Err(state("その場で済むクラスの持ち主の尋ねに、済んだ知らせが届いた"))
    }
}
