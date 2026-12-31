//! 資源の表の内容を引く頼み ([`sake_user32_core::tableask`]) を、モジュールの資源のディレクトリから答える。

use core::fmt::Debug;

use sake::end::End;
use sake::win::ctx::Ctx;
use sake::win::state;
use sake::win::step::{Arrived, Carried, Carry, Keep};
use sake_save::Save;
use sake_user32_core::tableask::{Found, TableResource};

use crate::User;
use crate::rescursor::table_bytes;

impl Carry<User> for TableResource {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, User>, keep: Keep<N>) -> Result<Carried<Option<Found>, N>, End> {
        let module = if self.module == 0 { ctx.core().image_base } else { self.module };
        let (_, core, env) = ctx.parts();
        let found = table_bytes(core, env, keep.api(), module, self.kind, &self.key)?;
        Ok(Carried::Now(found, keep))
    }

    fn received(_: Arrived<'_>) -> Result<Option<Found>, End> {
        Err(state("その場で済む資源の表の尋ねに、済んだ知らせが届いた"))
    }
}
