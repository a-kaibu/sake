//! 実行ファイルを起こす頼み ([`Launch`]) を kernel32 へ運ぶ。

use core::fmt::Debug;

use sake::end::End;
use sake::win::ctx::Ctx;
use sake::win::state;
use sake::win::step::{Arrived, Carried, Carry, Keep};
use sake_kernel32::child::{Shown, shell_launch};
use sake_save::Save;
use sake_shell32_core::execute::calls::Launch;

use super::Shell32;

impl Carry<Shell32> for Launch {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, Shell32>, keep: Keep<N>) -> Result<Carried<(), N>, End> {
        let Launch { path, command, answer, elevated, directory, show } = self;
        Ok(match shell_launch(&mut ctx.base(), &path, &command, answer, Shown { elevated, directory, show })? {
            Some(reply) => Carried::Later(reply),
            None => Carried::Now((), keep),
        })
    }

    fn received(_: Arrived<'_>) -> Result<(), End> {
        Err(state("実行ファイルを起こす頼みに、待ちの知らせは届かない"))
    }
}
