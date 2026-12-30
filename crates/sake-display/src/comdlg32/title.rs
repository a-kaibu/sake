//! `GetFileTitle` (A と W) の表と、名前を見せる仕事の記録の運び方。

use core::fmt::Debug;

use sake::end::End;
use sake::win::api::{Api, Widths, api};
use sake::win::companions::Deed;
use sake::win::ctx::Ctx;
use sake::win::state;
use sake::win::step::{Arrived, Carried, Carry, Keep};
use sake_comdlg32_core::calls::{FileTitle, Narrow, Shown, Titles, Wide};
use sake_save::Save;
use sake_winapi::guest::Guest;

use crate::comdlg32::Comdlg32;

/// 道筋の見せる名前の関数。
pub static APIS: [Api; 2] = [
    Api { widths: Widths::Narrow, ..api!(Comdlg32, "GetFileTitleA", step(titles) FileTitle<Narrow>) },
    Api { widths: Widths::Narrow, ..api!(Comdlg32, "GetFileTitleW", step(titles) FileTitle<Wide>) },
];

/// 名前を見せる関数の借りるもの。
fn titles<'a>(ctx: &'a mut Ctx<'_, '_, Comdlg32>) -> Titles<'a> {
    let code_page = ctx.core().code_page;
    let process = ctx.process();
    let (comdlg32, _, env) = ctx.parts();
    Titles { guest: Guest::new(env, process), code_page, begun: &mut comdlg32.titles }
}

impl Carry<Comdlg32> for Shown {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, Comdlg32>, keep: Keep<N>) -> Result<Carried<(), N>, End> {
        ctx.mark(Deed::FileTitle);
        Ok(Carried::Now((), keep))
    }

    fn received(_: Arrived<'_>) -> Result<(), End> {
        Err(state("その場で済む頼みに、戻りが届いた"))
    }
}
