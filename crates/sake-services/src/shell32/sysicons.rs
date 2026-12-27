//! システムのイメージ一覧を使う `SHGetFileInfoW`。処理は [`sake_shell32_core::sysicons::call`] で、一覧は comctl32 の入口に作らせる。

use core::fmt::Debug;

use sake::end::End;
use sake::win::Reply;
use sake::win::api::{Api, Dll, Widths, api};
use sake::win::callback::{Arg, Callback};
use sake::win::ctx::Ctx;
use sake::win::step::{Arrived, Carried, Carry, Guest, Keep};
use sake_save::Save;
use sake_shell32_core::sysicons::call::{GetFileInfoW, MakeList, View};

use crate::shell32::Shell32;

/// システムのイメージ一覧の関数。SHFILEINFOW の形は番地の幅で違うので、32 ビットのプログラムの呼び出しを扱う。
pub static APIS: [Api; 1] = [Api { widths: Widths::Narrow, ..api!(Shell32, "SHGetFileInfoW", step(view) GetFileInfoW) }];

/// 借りる状態。
fn view<'a>(ctx: &'a mut Ctx<'_, '_, Shell32>) -> View<'a> {
    let process = ctx.process();
    let (shell, _, env) = ctx.parts();
    View { guest: Guest::new(env, process), documents: &mut shell.documents_listed, namespace: &mut shell.namespace }
}

impl Carry<Shell32> for MakeList {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, Shell32>, keep: Keep<N>) -> Result<Carried<u32, N>, End> {
        let target = ctx.entry_address(Dll::Comctl32, "SystemImageList")?;
        Ok(Carried::Later(Reply::Call(Callback { target, args: vec![Arg::Value(self.side)], then: keep.then() })))
    }

    fn received(arrived: Arrived<'_>) -> Result<u32, End> {
        arrived.result()
    }
}
